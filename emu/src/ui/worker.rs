use crate::cpu::{BootStage, EmulatorSession};
use crate::flash::{AcptEntry, Slot, VirtualFlash};
use crate::mmio::MmioAccess;
use crate::ota::{OtaImage, VectorTable};
use crate::watchface::FACE_SIZE;
use anyhow::Result;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub(super) struct UiSnapshot {
    pub boot_ok: bool,
    pub running: bool,
    pub boot_stage: BootStage,
    pub stop_reason: Option<String>,
    pub loop_pc: Option<(u64, usize)>,
    pub pc: u64,
    pub total_steps: usize,
    pub idle_wfi_hits: usize,
    pub fb_seq: usize,
    /// Present only when `(fb_seq, surf_sig)` changed since the previous snapshot.
    pub fb_rgba: Option<Arc<Vec<u8>>>,
    pub regs: [u32; 16],
    pub top_reads: Vec<(u64, usize)>,
    pub top_writes: Vec<(u64, usize)>,
    pub overrides: Vec<(u64, u64)>,
    pub logs: Vec<String>,
    pub recent_mmio: Vec<MmioAccess>,
    pub flash: VirtualFlash,
    pub staged_slot: Option<Slot>,
    pub total_mmio_ops: usize,
    pub ota_magic: u32,
    pub ota_dev_id: u32,
    pub ota_len: usize,
    pub boot_checks: Vec<(&'static str, bool, String)>,
    pub vectors: VectorTable,
    pub paired: bool,
    pub skip_oobe: bool,
    pub emu_fps: f32,
    pub emu_mips: f32,
    pub topmost_view_id: Option<u16>,
    pub gpu_jobs: u64,
    pub bt_acks: u64,
    pub bt_ready: bool,
    pub bt_adv: bool,
    pub bt_scan: bool,
    pub bt_adv_bytes: usize,
    pub bt_rsp_bytes: usize,
    pub aot_active: bool,
    pub acpt_entries: Vec<AcptEntry>,
    pub sensors: crate::mmio::SensorState,
    pub dac_pcm_buffered: usize,
    pub live_audio: bool,
}

#[derive(Debug)]
pub(super) enum EmuCmd {
    SetRunning(bool),
    ClearStall,
    StepN(usize),
    Reset { skip_oobe: bool, battery_pct: u8 },
    SetSkipOobe(bool),
    SetPreferRealFb(bool),
    SetMmioOverride(u64, u64),
    Touch { x: u16, y: u16, pressed: bool },
    Crown { diff: i16, pressed: bool },
    CrownButton,
    SideButton,
    SimulatePair,
    SetSensors {
        hr_bpm: u8,
        spo2_pct: u8,
        steps: u32,
        temp_c: f32,
        backlight_pct: u8,
        motor_on: bool,
    },
    PushGps {
        lat_deg: f64,
        lon_deg: f64,
        sats: u8,
    },
    ExportDacWav {
        path: PathBuf,
        sample_rate: u32,
    },
    SetLiveAudio(bool),
    Shutdown,
}

pub(super) struct EmuWorker {
    tx: Sender<EmuCmd>,
    rx: Receiver<UiSnapshot>,
    join: Option<JoinHandle<()>>,
    pub snap: UiSnapshot,
}

impl EmuWorker {
    #[cfg(test)]
    pub fn spawn(
        ota_path: PathBuf,
        skip_oobe: bool,
        battery_pct: u8,
        prefer_real_fb: bool,
    ) -> Result<Self> {
        Self::spawn_with_nor(ota_path, skip_oobe, battery_pct, prefer_real_fb, None)
    }

    pub fn spawn_with_nor(
        ota_path: PathBuf,
        skip_oobe: bool,
        battery_pct: u8,
        prefer_real_fb: bool,
        nor_path: Option<PathBuf>,
    ) -> Result<Self> {
        let (cmd_tx, cmd_rx) = mpsc::channel::<EmuCmd>();
        let (snap_tx, snap_rx) = mpsc::channel::<UiSnapshot>();
        let (init_tx, init_rx) = mpsc::channel::<Result<UiSnapshot>>();

        let join = thread::Builder::new()
            .name(String::from("krono-emu-core"))
            .spawn(move || {
                // Construct Unicorn & EmulatorSession directly on the worker thread (not Send).
                let init = (|| -> Result<EmulatorSession> {
                    let ota = OtaImage::from_file(&ota_path)?;
                    let mut session = EmulatorSession::new_with_nor(ota, nor_path)?;
                    session.set_skip_oobe(skip_oobe);
                    session.set_battery_pct(battery_pct);
                    session.running = session.boot_ok;
                    Ok(session)
                })();
                let session = match init {
                    Ok(s) => {
                        let init_acpt = s.acpt_entries();
                        let first = build_snapshot(&s, None, false, skip_oobe, 0.0, 0.0, None, &init_acpt, false);
                        let _ = init_tx.send(Ok(first));
                        s
                    }
                    Err(e) => {
                        let _ = init_tx.send(Err(e));
                        return;
                    }
                };
                worker_loop(session, cmd_rx, snap_tx, skip_oobe, prefer_real_fb);
            })?;

        let initial_snap = init_rx
            .recv()
            .map_err(|_| anyhow::anyhow!("emulator worker thread exited during init"))??;

        Ok(Self {
            tx: cmd_tx,
            rx: snap_rx,
            join: Some(join),
            snap: initial_snap,
        })
    }

    pub fn send(&self, cmd: EmuCmd) {
        let _ = self.tx.send(cmd);
    }

    /// Drains all queued snapshots, keeping the latest framebuffer update if one arrived.
    pub fn poll_snapshot(&mut self) -> Option<Arc<Vec<u8>>> {
        let mut latest_fb: Option<Arc<Vec<u8>>> = None;
        while let Ok(s) = self.rx.try_recv() {
            if s.fb_rgba.is_some() {
                latest_fb = s.fb_rgba.clone();
            }
            self.snap = s;
        }
        latest_fb
    }
}

impl Drop for EmuWorker {
    fn drop(&mut self) {
        let _ = self.tx.send(EmuCmd::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

const MAX_LOG_LINES: usize = 160;

fn build_snapshot(
    session: &EmulatorSession,
    fb_rgba: Option<Arc<Vec<u8>>>,
    paired: bool,
    skip_oobe: bool,
    emu_fps: f32,
    emu_mips: f32,
    cached_meta: Option<&(Vec<(u64, usize)>, Vec<(u64, usize)>, VirtualFlash)>,
    acpt_entries: &[AcptEntry],
    live_audio: bool,
) -> UiSnapshot {
    let (_fb_addr, fb_seq) = session.fb_info();
    let logs = if session.logs.len() > MAX_LOG_LINES {
        session.logs[session.logs.len() - MAX_LOG_LINES..].to_vec()
    } else {
        session.logs.clone()
    };
    let (top_reads, top_writes, flash) = if let Some((tr, tw, fl)) = cached_meta {
        (tr.clone(), tw.clone(), fl.clone())
    } else {
        (session.top_reads(12), session.top_writes(12), session.flash.clone())
    };
    let (gpu_jobs, bt_acks, bt_ready, bt_adv, bt_scan, bt_adv_bytes, bt_rsp_bytes) = session.engine_stats();
    UiSnapshot {
        boot_ok: session.boot_ok,
        running: session.running,
        boot_stage: session.boot_stage,
        stop_reason: session.stop_reason.clone(),
        loop_pc: session.loop_pc,
        pc: session.pc,
        total_steps: session.total_steps,
        idle_wfi_hits: session.idle_wfi_hits,
        fb_seq,
        fb_rgba,
        regs: session.regs(),
        top_reads,
        top_writes,
        overrides: session.overrides(),
        logs,
        recent_mmio: session.recent_mmio(12),
        flash,
        staged_slot: session.staged_slot,
        total_mmio_ops: session.total_mmio_ops(),
        ota_magic: session.ota.magic,
        ota_dev_id: session.ota.dev_id,
        ota_len: session.ota.raw.len(),
        boot_checks: session.boot_checks.clone(),
        vectors: session.ota.vectors.clone(),
        paired,
        skip_oobe,
        emu_fps,
        emu_mips,
        topmost_view_id: session.topmost_view_id(),
        gpu_jobs,
        bt_acks,
        bt_ready,
        bt_adv,
        bt_scan,
        bt_adv_bytes,
        bt_rsp_bytes,
        aot_active: session.aot_active(),
        acpt_entries: acpt_entries.to_vec(),
        sensors: session.sensor_snapshot(),
        dac_pcm_buffered: session.dac_pcm_buffered(),
        live_audio,
    }
}

fn worker_loop(
    mut session: EmulatorSession,
    cmd_rx: Receiver<EmuCmd>,
    snap_tx: Sender<UiSnapshot>,
    mut skip_oobe: bool,
    mut prefer_real_fb: bool,
) {
    // Load precompiled pure-Rust AOT engine if present (5ms dlopen; falls back to Unicorn if absent).
    if std::env::var_os("KRONO_NO_AOT").is_none() {
        let _ = session.enable_aot_cached();
    }
    let acpt_entries = session.acpt_entries();
    let mut pending_touches: VecDeque<(u16, u16, bool)> = VecDeque::new();
    let mut pending_crown: VecDeque<(i16, bool)> = VecDeque::new();
    let mut pending_keys: VecDeque<u8> = VecDeque::new();
    let mut crown_app_list_open = false;
    let mut paired = false;
    let mut vsync_until: Option<Instant> = None;
    let mut pair_finish_at: Option<Instant> = None;
    let mut last_vsync_tick: Option<Instant> = None;
    let mut last_rtc_tick: Option<Instant> = None;
    let mut last_snap_at = Instant::now();
    let mut last_fb_seq = 0usize;
    let mut last_surf_sig = 0u64;
    let mut sent_any_fb = false;
    let mut perf_window_start = Instant::now();
    let mut perf_steps_start = session.total_steps;
    let mut perf_fb_frames = 0usize;
    let mut emu_fps = 0.0f32;
    let mut emu_mips = 0.0f32;
    let mut last_meta_at = Instant::now() - Duration::from_secs(1);
    let mut cached_meta: Option<(Vec<(u64, usize)>, Vec<(u64, usize)>, VirtualFlash)> = None;
    let mut audio_sink: Option<std::process::Child> = None;

    loop {
        let mut force_snap = false;
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                EmuCmd::Shutdown => {
                    if let Some(mut child) = audio_sink.take() {
                        drop(child.stdin.take());
                        let _ = child.wait();
                    }
                    return;
                }
                EmuCmd::SetRunning(r) => {
                    session.running = r;
                    force_snap = true;
                }
                EmuCmd::ClearStall => {
                    session.clear_stall();
                    force_snap = true;
                }
                EmuCmd::StepN(n) => {
                    session.running = false;
                    let _ = session.step_n(n);
                    force_snap = true;
                }
                EmuCmd::Reset {
                    skip_oobe: so,
                    battery_pct,
                } => {
                    let _ = session.reset();
                    skip_oobe = so;
                    paired = false;
                    crown_app_list_open = false;
                    pending_touches.clear();
                    pending_crown.clear();
                    pending_keys.clear();
                    vsync_until = None;
                    pair_finish_at = None;
                    last_vsync_tick = None;
                    last_rtc_tick = None;
                    last_fb_seq = 0;
                    last_surf_sig = 0;
                    sent_any_fb = false;
                    session.set_skip_oobe(so);
                    session.set_battery_pct(battery_pct);
                    session.running = session.boot_ok;
                    force_snap = true;
                }
                EmuCmd::SetSkipOobe(so) => {
                    skip_oobe = so;
                    session.set_skip_oobe(so);
                    force_snap = true;
                }
                EmuCmd::SetPreferRealFb(p) => {
                    prefer_real_fb = p;
                }
                EmuCmd::SetMmioOverride(addr, val) => {
                    session.set_mmio_override(addr, val);
                    force_snap = true;
                }
                EmuCmd::Touch { x, y, pressed } => {
                    if pressed {
                        // Preserve the initial touch-down anchor and spaced intermediate points so
                        // fast drags/swipes are never collapsed into a stationary tap!
                        if pending_touches.len() >= 2 {
                            let len = pending_touches.len();
                            let prev = pending_touches[len - 2];
                            let last = pending_touches[len - 1];
                            let dist = (last.0 as i32 - prev.0 as i32).abs()
                                + (last.1 as i32 - prev.1 as i32).abs();
                            if prev.2 && last.2 && dist < 32 {
                                pending_touches[len - 1] = (x, y, true);
                            } else {
                                pending_touches.push_back((x, y, true));
                            }
                        } else {
                            pending_touches.push_back((x, y, true));
                        }
                    } else {
                        pending_touches.push_back((x, y, false));
                    }
                    vsync_until = Some(Instant::now() + Duration::from_millis(1500));
                }
                EmuCmd::Crown { diff, pressed } => {
                    if let Some(last) = pending_crown.back_mut() {
                        if last.1 == pressed && (last.0 as i32) * (diff as i32) > 0 {
                            last.0 = (last.0 as i32 + diff as i32).clamp(-48, 48) as i16;
                        } else {
                            pending_crown.push_back((diff, pressed));
                        }
                    } else {
                        pending_crown.push_back((diff, pressed));
                    }
                    vsync_until = Some(Instant::now() + Duration::from_millis(1500));
                }
                EmuCmd::CrownButton => {
                    pending_keys.push_back(1);
                }
                EmuCmd::SideButton => {
                    pending_keys.push_back(2);
                }
                EmuCmd::SimulatePair => {
                    if session.simulate_pair() {
                        paired = true;
                        vsync_until = Some(Instant::now() + Duration::from_secs(5));
                        pair_finish_at = Some(Instant::now() + Duration::from_secs(2));
                        force_snap = true;
                    }
                }
                EmuCmd::SetSensors { hr_bpm, spo2_pct, steps, temp_c, backlight_pct, motor_on } => {
                    session.set_sensors(hr_bpm, spo2_pct, steps, temp_c, backlight_pct, motor_on);
                    force_snap = true;
                }
                EmuCmd::PushGps { lat_deg, lon_deg, sats } => {
                    session.push_gps_gga(lat_deg, lon_deg, sats);
                    force_snap = true;
                }
                EmuCmd::ExportDacWav { path, sample_rate } => {
                    let count = session.dac_pcm_buffered();
                    let wav = session.drain_dac_wav_bytes(sample_rate);
                    match std::fs::write(&path, wav) {
                        Ok(()) => session.logs.push(format!(
                            "[AUDIO] Exported {count} DAC_0 frames ({sample_rate} Hz) -> {}",
                            path.display()
                        )),
                        Err(e) => session.logs.push(format!(
                            "[AUDIO] Export failed ({}): {e}",
                            path.display()
                        )),
                    }
                    force_snap = true;
                }
                EmuCmd::SetLiveAudio(enable) => {
                    if enable && audio_sink.is_none() {
                        if let Some((bin, child)) = crate::mmio::MmioState::spawn_host_audio_sink(16_000) {
                            session.logs.push(format!("[AUDIO] Live streaming enabled via {bin} (16000 Hz)"));
                            audio_sink = Some(child);
                        } else {
                            session.logs.push(String::from("[AUDIO] No host audio player found (pw-cat/paplay/aplay)"));
                        }
                    } else if !enable {
                        if let Some(mut child) = audio_sink.take() {
                            drop(child.stdin.take());
                            let _ = child.wait();
                            session.logs.push(String::from("[AUDIO] Live streaming stopped"));
                        }
                    }
                    force_snap = true;
                }
            }
        }

        let (_fb_addr, fb_frame) = session.fb_info();
        let did_work = if session.running && session.stop_reason.is_none() {
            let need_boot_burst = session.boot_stage != BootStage::DisplayReady
                || (!session.is_custom_os()
                    && prefer_real_fb
                    && fb_frame < 8
                    && session.total_steps < 200_000_000);
            if need_boot_burst {
                let burst_start = Instant::now();
                while burst_start.elapsed() < Duration::from_millis(25)
                    && session.stop_reason.is_none()
                {
                    let (_, cur_frame) = session.fb_info();
                    if session.boot_stage == BootStage::DisplayReady
                        && (!prefer_real_fb || cur_frame >= 8 || session.total_steps >= 200_000_000)
                    {
                        break;
                    }
                    let _ = session.step_n(250_000);
                }
            } else {
                // Drain queued input BEFORE calling step_n(60_000) so idle_wfi doesn't get woken
                // by a background timer right before handling the user's button/touch/crown event!
                // Custom OS binaries use pure hardware GPIO/I2C IRQs (safe at any PC, no need to
                // wait for is_idle_wfi() which fast TIMER0 loops can immediately re-enter).
                if prefer_real_fb && (session.is_custom_os() || session.is_idle_wfi()) {
                    if let Some((tx, ty, pressed)) = pending_touches.pop_front() {
                        let _ = session.inject_touch_and_pump(tx, ty, pressed);
                        vsync_until = Some(Instant::now() + Duration::from_millis(1500));
                        force_snap = true;
                    } else if let Some(ev) = pending_keys.pop_front() {
                        match ev {
                            1 => {
                                let open = match session.topmost_view_id() {
                                    Some(59) => true,
                                    Some(_) => false,
                                    None => !crown_app_list_open,
                                };
                                if session.press_crown_button(open) {
                                    crown_app_list_open = open;
                                }
                            }
                            2 => {
                                if session.press_side_button() {
                                    crown_app_list_open = true;
                                }
                            }
                            _ => {}
                        }
                        vsync_until = Some(Instant::now() + Duration::from_millis(2000));
                        force_snap = true;
                    } else if let Some((diff, pressed)) = pending_crown.pop_front() {
                        let _ = session.inject_crown_and_pump(diff, pressed);
                        vsync_until = Some(Instant::now() + Duration::from_millis(1500));
                        force_snap = true;
                    }
                }

                if session.is_idle_wfi() {
                    let _ = session.step_n(60_000);
                } else {
                    let st_t0 = Instant::now();
                    while st_t0.elapsed() < Duration::from_millis(12)
                        && !session.is_idle_wfi()
                        && session.stop_reason.is_none()
                    {
                        let _ = session.step_n(120_000);
                    }
                }

                if let Some(deadline) = pair_finish_at {
                    if Instant::now() >= deadline && session.is_idle_wfi() {
                        pair_finish_at = None;
                        if session.finish_pair() {
                            skip_oobe = true;
                            vsync_until = Some(Instant::now() + Duration::from_secs(3));
                            force_snap = true;
                        }
                    }
                }

                let vsync_active = prefer_real_fb
                    && !session.is_custom_os()
                    && vsync_until
                        .map(|deadline| Instant::now() < deadline)
                        .unwrap_or(false);
                if vsync_active && session.is_idle_wfi() {
                    let due = last_vsync_tick
                        .map(|t| t.elapsed() >= Duration::from_millis(16))
                        .unwrap_or(true);
                    if due {
                        last_vsync_tick = Some(Instant::now());
                        let _ = session.tick_ui_vsync();
                        let _ = session.pump_lvgl_task_handler();
                    }
                }

                // Only tick the watchface when it is actually in the foreground and no input/scroll
                // animation is running (plate_dial_tick blocks ~250-780ms when called off-screen!).
                let has_pending_input = !pending_touches.is_empty()
                    || !pending_crown.is_empty()
                    || !pending_keys.is_empty();
                if prefer_real_fb
                    && !session.is_custom_os()
                    && skip_oobe
                    && !crown_app_list_open
                    && !vsync_active
                    && !has_pending_input
                    && session.is_idle_wfi()
                {
                    let now = Instant::now();
                    if let Some(last) = last_rtc_tick {
                        if last.elapsed() >= Duration::from_secs(1) {
                            let elapsed_ms = last.elapsed().as_millis().clamp(1, 5_000) as u32;
                            last_rtc_tick = Some(now);
                            let _ = session.tick_watchface(elapsed_ms);
                        }
                    } else {
                        last_rtc_tick = Some(now);
                    }
                }
            }
            true
        } else {
            false
        };

        if session.dac_pcm_buffered() > 0 {
            if let Some(ref mut child) = audio_sink {
                if let Some(ref mut stdin) = child.stdin {
                    if session.stream_dac_pcm_to_writer(stdin).is_err() {
                        audio_sink = None;
                        session.logs.push(String::from("[AUDIO] Live audio pipe closed"));
                    }
                }
            }
        }

        let (fb_addr, fb_seq) = session.fb_info();
        let surf_sig = session.view_surface_signature();
        let fb_changed =
            fb_addr.is_some() && (fb_seq != last_fb_seq || surf_sig != last_surf_sig || !sent_any_fb);
        if force_snap || fb_changed || last_snap_at.elapsed() >= Duration::from_millis(33) {
            let fb_rgba = if fb_changed {
                session
                    .read_framebuffer_rgba(FACE_SIZE, FACE_SIZE)
                    .map(|buf| {
                        last_fb_seq = fb_seq;
                        last_surf_sig = surf_sig;
                        sent_any_fb = true;
                        perf_fb_frames += 1;
                        Arc::new(buf)
                    })
            } else {
                None
            };
            let perf_dt = perf_window_start.elapsed().as_secs_f32();
            if perf_dt >= 1.0 {
                let cur_steps = session.total_steps.max(session.hook_total_steps());
                emu_fps = perf_fb_frames as f32 / perf_dt;
                let ds = cur_steps.saturating_sub(perf_steps_start);
                emu_mips = ds as f32 / perf_dt / 1_000_000.0;
                perf_window_start = Instant::now();
                perf_steps_start = cur_steps;
                perf_fb_frames = 0;
            }
            if force_snap || cached_meta.is_none() || last_meta_at.elapsed() >= Duration::from_millis(250) {
                cached_meta = Some((
                    session.top_reads(12),
                    session.top_writes(12),
                    session.flash.clone(),
                ));
                last_meta_at = Instant::now();
            }
            let snap = build_snapshot(
                &session,
                fb_rgba,
                paired,
                skip_oobe,
                emu_fps,
                emu_mips,
                cached_meta.as_ref(),
                &acpt_entries,
                audio_sink.is_some(),
            );
            if snap_tx.send(snap).is_err() {
                return;
            }
            last_snap_at = Instant::now();
        }

        let has_input = !pending_touches.is_empty() || !pending_crown.is_empty() || !pending_keys.is_empty();
        if !did_work {
            thread::sleep(Duration::from_millis(10));
        } else if session.is_idle_wfi() && !has_input {
            thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_end_to_end_crown_notif_and_fps() {
        let ota_path = PathBuf::from(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
        );
        let nor_path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
        if !ota_path.exists() || !nor_path.exists() {
            return;
        }
        let mut w = EmuWorker::spawn(ota_path, true, 78, true).expect("spawn EmuWorker");
        let wait_for = |w: &mut EmuWorker, ms: u64| -> Option<Arc<Vec<u8>>> {
            let t0 = Instant::now();
            let mut last_fb = None;
            while t0.elapsed() < Duration::from_millis(ms) {
                if let Some(fb) = w.poll_snapshot() {
                    last_fb = Some(fb);
                }
                thread::sleep(Duration::from_millis(15));
            }
            last_fb
        };
        // Wait for DisplayReady + fb_seq >= 8 (real boot through worker thread).
        let t_boot = Instant::now();
        while t_boot.elapsed() < Duration::from_secs(25) {
            let _ = w.poll_snapshot();
            if w.snap.boot_stage == BootStage::DisplayReady && w.snap.fb_seq >= 8 {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(w.snap.boot_stage, BootStage::DisplayReady);
        let boot_s = t_boot.elapsed().as_secs_f32();
        // Wait for watchface to actually settle at idle (wfi > 245), capturing latest fb.
        let mut last_settled_fb: Option<Arc<Vec<u8>>> = None;
        let t_settle = Instant::now();
        while t_settle.elapsed() < Duration::from_secs(20) {
            if let Some(fb) = w.poll_snapshot() {
                last_settled_fb = Some(fb);
            }
            if w.snap.idle_wfi_hits > 245 && last_settled_fb.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        let home_initial = wait_for(&mut w, 1_500)
            .or(last_settled_fb)
            .expect("initial watchface");
        let _ = &home_initial;
        eprintln!(
            "[WORKER-BENCH] boot={boot_s:.2}s aot={} watchface: top_vid={:?} mips={:.1} fb/s={:.1} steps={} wfi={}",
            w.snap.aot_active, w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps, w.snap.total_steps, w.snap.idle_wfi_hits
        );
        assert_eq!(w.snap.topmost_view_id, Some(59));

        // 1. Crown button -> apps_view (134), then crown scroll 3x (pressed: true, diff: 12).
        w.send(EmuCmd::CrownButton);
        let app_before = wait_for(&mut w, 2_500).expect("apps_view frame");
        assert_eq!(w.snap.topmost_view_id, Some(134), "expected apps_view 134");
        let mut app_after = app_before.clone();
        for _ in 0..3 {
            w.send(EmuCmd::Crown { diff: 12, pressed: true });
            if let Some(fb) = wait_for(&mut w, 500) {
                app_after = fb;
            }
        }
        if let Some(fb) = wait_for(&mut w, 600) {
            app_after = fb;
        }
        let app_diff = app_before
            .chunks_exact(4)
            .zip(app_after.chunks_exact(4))
            .filter(|(a, b)| {
                (a[0] as i32 - b[0] as i32).abs()
                    + (a[1] as i32 - b[1] as i32).abs()
                    + (a[2] as i32 - b[2] as i32).abs()
                    > 30
            })
            .count();
        let app_green = app_after
            .chunks_exact(4)
            .filter(|p| p[1] > 140 && p[0] < 120 && p[2] < 120)
            .count();
        eprintln!(
            "[WORKER-BENCH] apps_view: top_vid={:?} diff={app_diff} green_px={app_green} mips={:.1} fb/s={:.1}",
            w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps
        );
        assert!(app_diff > 10_000, "worker crown scroll should move apps_view, got {app_diff}");
        assert!(app_green > 8_000, "worker apps_view icons should survive scroll, got {app_green}");

        // 2. Side button -> sport_list_view (88), then crown scroll 3x.
        w.send(EmuCmd::SideButton);
        let sport_before = wait_for(&mut w, 2_500).expect("sport_list frame");
        assert_eq!(w.snap.topmost_view_id, Some(88), "expected sport_list_view 88");
        let mut sport_after = sport_before.clone();
        for _ in 0..3 {
            w.send(EmuCmd::Crown { diff: 12, pressed: true });
            if let Some(fb) = wait_for(&mut w, 500) {
                sport_after = fb;
            }
        }
        if let Some(fb) = wait_for(&mut w, 600) {
            sport_after = fb;
        }
        let sport_diff = sport_before
            .chunks_exact(4)
            .zip(sport_after.chunks_exact(4))
            .filter(|(a, b)| {
                (a[0] as i32 - b[0] as i32).abs()
                    + (a[1] as i32 - b[1] as i32).abs()
                    + (a[2] as i32 - b[2] as i32).abs()
                    > 30
            })
            .count();
        eprintln!(
            "[WORKER-BENCH] sport_list_view: top_vid={:?} diff={sport_diff} mips={:.1} fb/s={:.1}",
            w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps
        );
        assert!(sport_diff > 10_000, "worker crown scroll should move sport_list_view, got {sport_diff}");

        // 3. Crown button from sport_list_view -> wait for real return to watchface view 59!
        //    (go_home tears down sport_list_view and rebuilds the 3-view launcher carousel ~6.6s).
        w.send(EmuCmd::CrownButton);
        let mut home = sport_after.clone();
        let t_home = Instant::now();
        while t_home.elapsed() < Duration::from_secs(15) {
            if let Some(fb) = w.poll_snapshot() {
                home = fb;
            }
            if w.snap.topmost_view_id == Some(59) {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        let _ = wait_for(&mut w, 500).map(|fb| home = fb);
        eprintln!(
            "[WORKER-BENCH] after CrownButton(home): top_vid={:?} elapsed={:.2}s mips={:.1} fb/s={:.1}",
            w.snap.topmost_view_id, t_home.elapsed().as_secs_f32(), w.snap.emu_mips, w.snap.emu_fps
        );
        assert_eq!(w.snap.topmost_view_id, Some(59), "expected CrownButton from sport_list_view to return to view 59");

        // 4. Swipe down -> notifications (67), then swipe up -> close back to view 59!
        let mut notif_open = home.clone();
        w.send(EmuCmd::Touch { x: 233, y: 35, pressed: true });
        for i in 1..=12u16 {
            if let Some(fb) = wait_for(&mut w, 30) {
                notif_open = fb;
            }
            w.send(EmuCmd::Touch { x: 233, y: 35 + (410 - 35) * i / 12, pressed: true });
        }
        w.send(EmuCmd::Touch { x: 233, y: 410, pressed: false });
        if let Some(fb) = wait_for(&mut w, 2_000) {
            notif_open = fb;
        }
        let notif_diff = home
            .chunks_exact(4)
            .zip(notif_open.chunks_exact(4))
            .filter(|(a, b)| {
                (a[0] as i32 - b[0] as i32).abs()
                    + (a[1] as i32 - b[1] as i32).abs()
                    + (a[2] as i32 - b[2] as i32).abs()
                    > 30
            })
            .count();
        eprintln!(
            "[WORKER-BENCH] notif_open: top_vid={:?} diff={notif_diff} mips={:.1} fb/s={:.1}",
            w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps
        );
        assert_eq!(w.snap.topmost_view_id, Some(67), "expected view 67 notifications topmost");
        assert!(notif_diff > 20_000, "worker swipe should open notifications, got {notif_diff}");

        w.send(EmuCmd::Touch { x: 233, y: 400, pressed: true });
        for i in 1..=12u16 {
            let _ = wait_for(&mut w, 30);
            w.send(EmuCmd::Touch { x: 233, y: 400 - (400 - 80) * i / 12, pressed: true });
        }
        w.send(EmuCmd::Touch { x: 233, y: 80, pressed: false });
        let t_close = Instant::now();
        while t_close.elapsed() < Duration::from_secs(5) {
            let _ = w.poll_snapshot();
            if w.snap.topmost_view_id == Some(59) {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        eprintln!(
            "[WORKER-BENCH] notif_closed: top_vid={:?} elapsed={:.2}s mips={:.1} fb/s={:.1} gpu_jobs={} bt_ready={} bt_acks={}",
            w.snap.topmost_view_id, t_close.elapsed().as_secs_f32(), w.snap.emu_mips, w.snap.emu_fps,
            w.snap.gpu_jobs, w.snap.bt_ready, w.snap.bt_acks
        );
        assert_eq!(w.snap.topmost_view_id, Some(59), "expected swipe-up to close notifications back to view 59");
        assert!(w.snap.gpu_jobs > 100, "expected krono-gpu-de to execute async jobs, got {}", w.snap.gpu_jobs);
        assert!(w.snap.stop_reason.is_none());
    }

    #[test]
    fn worker_custom_os_touch_buttons_and_crown() {
        let ota_path = PathBuf::from("/tmp/opencode/krono_os.ota");
        if !ota_path.is_file() {
            assert!(
                std::env::var_os("KRONO_REQUIRE_CUSTOM_OS").is_none(),
                "KRONO_REQUIRE_CUSTOM_OS=1 but {} is missing — run ./scripts/run_os.sh --test",
                ota_path.display()
            );
            return;
        }
        let mut w = EmuWorker::spawn(ota_path, false, 80, true).expect("spawn custom OS worker");
        let wait_fb_after = |w: &mut EmuWorker, min_seq: usize, ms: u64| -> Option<Arc<Vec<u8>>> {
            let t0 = Instant::now();
            let mut last = None;
            while t0.elapsed() < Duration::from_millis(ms) {
                if let Some(fb) = w.poll_snapshot() {
                    last = Some(fb);
                }
                if w.snap.fb_seq > min_seq && last.is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
            last
        };
        let watch_fb = wait_fb_after(&mut w, 0, 10_000).expect("initial custom OS watchface");
        assert_eq!(w.snap.boot_stage, BootStage::DisplayReady);
        assert!(w.snap.stop_reason.is_none(), "halted at boot: {:?}", w.snap.stop_reason);

        // 1. Exact watch_bezel.rs click sequence on SETTINGS (233, 362): false -> true -> false.
        let s0 = w.snap.fb_seq;
        w.send(EmuCmd::Touch { x: 233, y: 362, pressed: false });
        w.send(EmuCmd::Touch { x: 233, y: 362, pressed: true });
        thread::sleep(Duration::from_millis(80));
        w.send(EmuCmd::Touch { x: 233, y: 362, pressed: false });
        let settings_fb = wait_fb_after(&mut w, s0, 10_000).expect("SETTINGS tap redraw");
        let diff_settings = watch_fb
            .chunks_exact(4)
            .zip(settings_fb.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff_settings > 5_000, "EmuWorker tap on SETTINGS failed (diff={diff_settings})");
        assert!(w.snap.stop_reason.is_none());

        // 2. CrownButton returns Home from Settings.
        let s1 = w.snap.fb_seq;
        w.send(EmuCmd::CrownButton);
        let _ = wait_fb_after(&mut w, s1, 10_000).expect("CrownButton home redraw");
        assert!(w.snap.stop_reason.is_none());

        // 3. SideButton jumps directly to Stopwatch.
        let s2 = w.snap.fb_seq;
        w.send(EmuCmd::SideButton);
        let sw_fb = wait_fb_after(&mut w, s2, 10_000).expect("SideButton stopwatch redraw");
        let diff_sw = watch_fb
            .chunks_exact(4)
            .zip(sw_fb.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff_sw > 5_000, "EmuWorker SideButton failed (diff={diff_sw})");

        // 4. Crown scroll wheel cycles to next screen (Settings).
        let s3 = w.snap.fb_seq;
        w.send(EmuCmd::Crown { diff: 12, pressed: true });
        let _ = wait_fb_after(&mut w, s3, 10_000).expect("Crown scroll redraw");
        assert!(w.snap.stop_reason.is_none());
    }
}
