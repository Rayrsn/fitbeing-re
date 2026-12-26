use crate::cpu::{BootStage, EmulatorSession};
use crate::flash::{Slot, VirtualFlash};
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
    Shutdown,
}

pub(super) struct EmuWorker {
    tx: Sender<EmuCmd>,
    rx: Receiver<UiSnapshot>,
    join: Option<JoinHandle<()>>,
    pub snap: UiSnapshot,
}

impl EmuWorker {
    pub fn spawn(
        ota_path: PathBuf,
        skip_oobe: bool,
        battery_pct: u8,
        prefer_real_fb: bool,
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
                    let mut session = EmulatorSession::new(ota)?;
                    session.set_skip_oobe(skip_oobe);
                    session.set_battery_pct(battery_pct);
                    session.running = session.boot_ok;
                    Ok(session)
                })();
                let session = match init {
                    Ok(s) => {
                        let first = build_snapshot(&s, None, false, skip_oobe, 0.0, 0.0, None);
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
    }
}

fn worker_loop(
    mut session: EmulatorSession,
    cmd_rx: Receiver<EmuCmd>,
    snap_tx: Sender<UiSnapshot>,
    mut skip_oobe: bool,
    mut prefer_real_fb: bool,
) {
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

    loop {
        let mut force_snap = false;
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                EmuCmd::Shutdown => return,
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
                        if let Some(last) = pending_touches.back_mut() {
                            if last.2 {
                                *last = (x, y, true);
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
            }
        }

        let (_fb_addr, fb_frame) = session.fb_info();
        let did_work = if session.running && session.stop_reason.is_none() {
            if session.boot_stage != BootStage::DisplayReady
                || (prefer_real_fb && fb_frame < 8 && session.total_steps < 200_000_000)
            {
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

                if prefer_real_fb && session.is_idle_wfi() {
                    if let Some((tx, ty, pressed)) = pending_touches.pop_front() {
                        let _ = session.inject_touch_and_pump(tx, ty, pressed);
                        vsync_until = Some(Instant::now() + Duration::from_millis(1500));
                        force_snap = true;
                    } else if let Some(ev) = pending_keys.pop_front() {
                        match ev {
                            1 => {
                                let open = !crown_app_list_open;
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
            if perf_dt >= 0.5 {
                emu_fps = perf_fb_frames as f32 / perf_dt;
                let ds = session.total_steps.saturating_sub(perf_steps_start);
                emu_mips = ds as f32 / perf_dt / 1_000_000.0;
                perf_window_start = Instant::now();
                perf_steps_start = session.total_steps;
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
