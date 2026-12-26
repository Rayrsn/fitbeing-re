use super::bus::SharedBus;
use super::display::decode_rgb565_to_rgba;
use super::engines::{BtEngine, GpuEngine};
use super::exc::{enter_exception, handle_exc_return};
use super::hooks::{attach_code_hook, attach_intr_hook};
use super::{setup_unicorn, setup_unicorn_with_nor, FirmwareProfile, HookState, RunReport, RETURN_SENTINEL};
use crate::flash::NorFlashImage;
use crate::mmio::{describe_addr, MmioState};
use crate::ota::OtaImage;
use anyhow::{anyhow, Result};
use std::cell::RefCell;
use std::rc::Rc;
use unicorn_engine::{RegisterARM, Unicorn};

fn execute_oneshot(
    mut uc: Unicorn<'static, ()>,
    mmio: Rc<RefCell<MmioState>>,
    nor: Rc<RefCell<Option<NorFlashImage>>>,
    gpu: Rc<RefCell<GpuEngine>>,
    bt: Rc<RefCell<BtEngine>>,
    bus: SharedBus,
    start_pc: u64,
    end_pc: u64,
    hard_fault_pc: Option<u64>,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
    profile: FirmwareProfile,
    gdb_port: Option<u16>,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    let hook_state = Rc::new(RefCell::new(HookState {
        burst_steps: 0,
        burst_limit: max_steps,
        hard_fault_pc,
        skip_oobe,
        profile,
        recomp_enabled: true,
        ..Default::default()
    }));
    attach_code_hook(
        &mut uc,
        Rc::clone(&hook_state),
        Rc::clone(&mmio),
        nor,
        Rc::clone(&gpu),
        bt,
        bus.clone(),
    )?;
        attach_intr_hook(&mut uc, Rc::clone(&hook_state))?;

    let mut gdb_state: Option<(crate::gdb::GdbTarget, std::net::TcpStream)> =
        if let Some(port) = gdb_port {
            println!("  [GDB] Listening on 127.0.0.1:{port} ...");
            let stream = crate::gdb::GdbTarget::accept_local(port)?;
            println!("  [GDB] Client connected");
            Some((crate::gdb::GdbTarget::default(), stream))
        } else {
            None
        };
    let mut cur_pc = start_pc;
    let mut emu_res = Ok(());
    let mut exc_iters = 0usize;
    let mut gdb_single_step = false;
    loop {
        if let Some((ref mut target, ref mut stream)) = gdb_state {
            let reg_ids = [
                RegisterARM::R0, RegisterARM::R1, RegisterARM::R2, RegisterARM::R3,
                RegisterARM::R4, RegisterARM::R5, RegisterARM::R6, RegisterARM::R7,
                RegisterARM::R8, RegisterARM::R9, RegisterARM::R10, RegisterARM::R11,
                RegisterARM::R12, RegisterARM::SP, RegisterARM::LR,
            ];
            let mut regs = [0u32; 16];
            for (i, &rid) in reg_ids.iter().enumerate() {
                regs[i] = uc.reg_read(rid).unwrap_or(0) as u32;
            }
            regs[15] = (cur_pc as u32) & !1;
            let xpsr = uc.reg_read(RegisterARM::CPSR).unwrap_or(0x0100_0000) as u32;
            match target.serve_stream(
                stream,
                &regs,
                xpsr,
                |addr, len| bus.mem_read_vec(addr as u64, len),
                |addr, bytes| uc.mem_write(addr as u64, bytes).is_ok(),
            ) {
                Ok(Some(crate::gdb::GdbAction::Step)) => gdb_single_step = true,
                Ok(Some(crate::gdb::GdbAction::Continue)) => gdb_single_step = false,
                Ok(None) | Err(_) => {
                    gdb_state = None;
                    gdb_single_step = false;
                }
                _ => {}
            }
        }
        let (remaining, already_stopped) = {
            let st = hook_state.borrow();
            (st.burst_limit.saturating_sub(st.burst_steps), st.stop_reason.is_some())
        };
        if remaining == 0 || already_stopped {
            break;
        }
        let slice = if gdb_single_step { 1 } else { remaining };
        emu_res = uc.emu_start(cur_pc | 1, end_pc, 0, slice);
        cur_pc = uc.reg_read(RegisterARM::PC).unwrap_or(cur_pc);

        let pending = hook_state.borrow_mut().pending_exception.take();
        if let Some(exc_num) = pending {
            exc_iters += 1;
            if exc_iters > 20_000 {
                hook_state.borrow_mut().stop_reason = Some(format!(
                    "excessive exception transitions ({exc_iters}) @ 0x{cur_pc:08x}"
                ));
                break;
            }
            let vtor = mmio.borrow().vtor;
            if let Ok(handler) = enter_exception(&mut uc, vtor, exc_num) {
                if exc_iters <= 20 {
                    let msg = format!("[EXC] enter {exc_num} from 0x{cur_pc:08x} -> 0x{handler:08x}");
                    hook_state.borrow_mut().rom_calls.push(msg);
                }
                hook_state.borrow_mut().in_handler = true;
                cur_pc = handler;
                continue;
            }
            break;
        }

        if (cur_pc & 0xffff_ffe0) == 0xffff_ffe0 {
            exc_iters += 1;
            if exc_iters > 20_000 {
                hook_state.borrow_mut().stop_reason = Some(format!(
                    "excessive exception transitions ({exc_iters}) @ 0x{cur_pc:08x}"
                ));
                break;
            }
            let lr_val = uc.reg_read(RegisterARM::LR).unwrap_or(cur_pc);
            let exc_ret = if (lr_val & 0xffff_ffe0) == 0xffff_ffe0 { lr_val } else { cur_pc };
            if let Ok(ret_pc) = handle_exc_return(&mut uc, exc_ret) {
                if exc_iters <= 20 {
                    let msg = format!("[EXC] ret 0x{exc_ret:08x} -> 0x{ret_pc:08x}");
                    hook_state.borrow_mut().rom_calls.push(msg);
                }
                hook_state.borrow_mut().in_handler = false;
                cur_pc = ret_pc;
                emu_res = Ok(());
                continue;
            }
            break;
        }
        if emu_res.is_ok()
            && remaining > 0
            && cur_pc != end_pc
            && hook_state.borrow().stop_reason.is_none()
        {
            let mut insn = [0u8; 2];
            let was_wfi = uc.mem_read(cur_pc.saturating_sub(2), &mut insn).is_ok()
                && insn == [0x30, 0xbf];
            let in_handler = hook_state.borrow().in_handler;
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            let timer_enabled = (mmio.borrow().nvic_iser0 & (1 << 2)) != 0;
            if was_wfi && !in_handler && timer_enabled {
                exc_iters += 1;
                if exc_iters > 20_000 {
                    hook_state.borrow_mut().stop_reason = Some(format!(
                        "excessive exception transitions ({exc_iters}) @ 0x{cur_pc:08x}"
                    ));
                    break;
                }
                let vtor = {
                    let mut mm = mmio.borrow_mut();
                    mm.advance_timer(320_000);
                    mm.regs
                        .entry(0x4000_c100)
                        .and_modify(|v| *v |= 0x4)
                        .or_insert(0x4);
                    if primask != 0 || basepri != 0 {
                        mm.timer0_irq_pending = true;
                    }
                    mm.vtor
                };
                if primask == 0 && basepri == 0 {
                    if let Ok(handler) = enter_exception(&mut uc, vtor, 18) {
                        if exc_iters <= 20 {
                            hook_state.borrow_mut().rom_calls.push(format!(
                                "[EXC] wfi-wake 18 from 0x{cur_pc:08x} -> 0x{handler:08x}"
                            ));
                        }
                        hook_state.borrow_mut().in_handler = true;
                        cur_pc = handler;
                        continue;
                    }
                } else {
                    continue;
                }
            }
        }
        if gdb_single_step {
            if let Some((_, ref mut stream)) = gdb_state {
                use std::io::Write;
                let _ = stream.write_all(crate::gdb::frame_packet("S05").as_bytes());
                let _ = stream.flush();
            }
            continue;
        }
        break;
    }
    let mut stop_reason = hook_state
        .borrow()
        .stop_reason
        .clone()
        .unwrap_or_else(|| {
            if hook_state.borrow().burst_steps >= max_steps {
                format!("reached max_steps ({max_steps})")
            } else {
                String::from("completed")
            }
        });
    if let Err(err) = emu_res {
        let cur_pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
        stop_reason = format!("unicorn error @ 0x{cur_pc:08x}: {err:?}");
    }

    let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
    let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
    let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
    let r3 = uc.reg_read(RegisterARM::R3).unwrap_or(0) as u32;
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0) as u32;
    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;
    let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0) as u32;

    let (steps, loop_pc, rom_calls, recent_pcs) = {
        let mut hs = hook_state.borrow_mut();
        let mut pcs = Vec::with_capacity(8);
        for i in 0..8 {
            let p = hs.recent_pcs[(hs.recent_pc_idx + i) & 7];
            if p != 0 {
                pcs.push(p);
            }
        }
        (
            hs.burst_steps,
            hs.loop_pc,
            std::mem::take(&mut hs.rom_calls),
            pcs,
        )
    };
    let lr_addr = (lr as u64 & !1).saturating_sub(8);
    let lr_bytes = uc.mem_read_as_vec(lr_addr, 16).unwrap_or_default();
    gpu.borrow().wait_idle();
    let mut mm = mmio.borrow_mut();
    let auto_unblocks = std::mem::take(&mut mm.auto_events);
    let fb_addr = mm.psram_fb_addr.or(mm.fb_addr);
    let fb_rgba = if capture_fb {
        crate::cpu::display::composite_view_surfaces_rgba(&uc, &mm, 466, 466).or_else(|| {
            fb_addr.and_then(|addr| {
                let raw = uc.mem_read_as_vec(addr, 466 * 466 * 2).ok()?;
                if !raw.iter().any(|&b| b != 0) {
                    return None;
                }
                Some(decode_rgb565_to_rgba(&raw, 466, 466))
            })
        })
    } else {
        None
    };

    Ok((
        RunReport {
            steps,
            stop_reason,
            r0,
            r1,
            r2,
            r3,
            sp,
            lr,
            pc,
            loop_pc,
            rom_calls,
            auto_unblocks,
            recent_pcs,
            lr_bytes,
            fb_addr,
            fb_frame_count: if mm.psram_fb_addr.is_some() { mm.psram_fb_seq } else { mm.fb_frame_count },
            top_reads: mm.top_reads(10),
            top_writes: mm.top_writes(10),
            recent_mmio: mm.recent.iter().rev().take(8).cloned().rev().collect(),
        },
        fb_rgba,
    ))
}

#[allow(dead_code)]
pub fn run_boot(ota: &OtaImage, max_steps: usize) -> Result<RunReport> {
    Ok(run_boot_with_fb(ota, max_steps, false, false)?.0)
}

pub fn run_boot_with_fb(
    ota: &OtaImage,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    run_boot_with_options(ota, max_steps, capture_fb, skip_oobe, None)
}

pub fn run_boot_with_options(
    ota: &OtaImage,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
    rtc_override: Option<chrono::NaiveDateTime>,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    run_boot_with_nor(ota, max_steps, capture_fb, skip_oobe, rtc_override, None)
}

pub fn run_boot_with_nor(
    ota: &OtaImage,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
    rtc_override: Option<chrono::NaiveDateTime>,
    nor_path: Option<&std::path::Path>,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    run_boot_with_nor_and_gdb(ota, max_steps, capture_fb, skip_oobe, rtc_override, nor_path, None)
}

pub fn run_boot_with_nor_and_gdb(
    ota: &OtaImage,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
    rtc_override: Option<chrono::NaiveDateTime>,
    nor_path: Option<&std::path::Path>,
    gdb_port: Option<u16>,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    run_boot_with_options_full(ota, max_steps, capture_fb, skip_oobe, rtc_override, nor_path, gdb_port, None)
}

pub fn run_boot_with_options_full(
    ota: &OtaImage,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
    rtc_override: Option<chrono::NaiveDateTime>,
    nor_path: Option<&std::path::Path>,
    gdb_port: Option<u16>,
    audio_wav: Option<(&std::path::Path, u32)>,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    let (mut uc, mmio, nor, gpu, bt, bus) = setup_unicorn_with_nor(ota, nor_path)?;
    let nor_persist = Rc::clone(&nor);
    let mmio_audio = Rc::clone(&mmio);
    mmio.borrow_mut().rtc_override = rtc_override;
    uc.reg_write(RegisterARM::SP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::MSP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write MSP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, 0xffff_ffff)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

    let reset = ota.vectors.reset_handler as u64;
    let hf = (ota.vectors.hard_fault & !1) as u64;
    let profile = FirmwareProfile::detect(ota.zephyr_xip_bytes());
    let res = execute_oneshot(uc, mmio, nor, gpu, bt, bus, reset, 0xffff_fffe, Some(hf), max_steps, capture_fb, skip_oobe, profile, gdb_port)?;
    if let Some(path) = nor_path {
        if let Some(ref img) = *nor_persist.borrow() {
            img.save_to_file(path)?;
        }
    }
    if let Some((wav_path, sample_rate)) = audio_wav {
        let mut mm = mmio_audio.borrow_mut();
        if !mm.dac_pcm_ring.is_empty() {
            let wav = mm.drain_dac_pcm_wav_bytes(sample_rate);
            std::fs::write(wav_path, wav)?;
        }
    }
    Ok(res)
}

pub fn run_boot_with_audio(
    ota: &OtaImage,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
    nor_path: Option<&std::path::Path>,
    gdb_port: Option<u16>,
    audio_wav: Option<(&std::path::Path, u32)>,
    play_audio: bool,
    audio_rate: u32,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    let (mut uc, mmio, nor, gpu, bt, bus) = setup_unicorn_with_nor(ota, nor_path)?;
    let nor_persist = Rc::clone(&nor);
    let mmio_audio = Rc::clone(&mmio);
    uc.reg_write(RegisterARM::SP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::MSP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write MSP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, 0xffff_ffff)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

    let reset = ota.vectors.reset_handler as u64;
    let hf = (ota.vectors.hard_fault & !1) as u64;
    let profile = FirmwareProfile::detect(ota.zephyr_xip_bytes());
    let res = execute_oneshot(uc, mmio, nor, gpu, bt, bus, reset, 0xffff_fffe, Some(hf), max_steps, capture_fb, skip_oobe, profile, gdb_port)?;
    if let Some(path) = nor_path {
        if let Some(ref img) = *nor_persist.borrow() {
            img.save_to_file(path)?;
        }
    }
    let mut mm = mmio_audio.borrow_mut();
    if let Some((wav_path, sample_rate)) = audio_wav {
        if !mm.dac_pcm_ring.is_empty() {
            if play_audio {
                let wav = mm.drain_dac_pcm_wav_bytes(sample_rate);
                std::fs::write(wav_path, &wav)?;
                if wav.len() > 44 {
                    for c in wav[44..].chunks_exact(4) {
                        mm.dac_pcm_ring.push_back(u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
                    }
                }
            } else {
                let wav = mm.drain_dac_pcm_wav_bytes(sample_rate);
                std::fs::write(wav_path, wav)?;
            }
        }
    }
    if play_audio && !mm.dac_pcm_ring.is_empty() {
        match mm.play_dac_pcm_live(audio_rate) {
            Ok((bin, frames)) => println!("  Played {frames} DAC_0 frames live via {bin} ({audio_rate} Hz)"),
            Err(e) => println!("  Live audio playback unavailable: {e}"),
        }
    }
    Ok(res)
}

pub fn run_function(ota: &OtaImage, addr: u64, args: &[u32], max_steps: usize) -> Result<RunReport> {
    let (mut uc, mmio, nor, gpu, bt, bus) = setup_unicorn(ota)?;
    uc.reg_write(RegisterARM::SP, 0x2ff7_8000)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, RETURN_SENTINEL | 1)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

    let arg_regs = [RegisterARM::R0, RegisterARM::R1, RegisterARM::R2, RegisterARM::R3];
    for (i, &val) in args.iter().take(4).enumerate() {
        uc.reg_write(arg_regs[i], val as u64)
            .map_err(|e| anyhow!("reg_write R{i} failed: {e:?}"))?;
    }

    let hf = (ota.vectors.hard_fault & !1) as u64;
    let profile = FirmwareProfile::detect(ota.zephyr_xip_bytes());
    Ok(execute_oneshot(uc, mmio, nor, gpu, bt, bus, addr, RETURN_SENTINEL, Some(hf), max_steps, false, false, profile, None)?.0)
}

pub fn print_report(report: &RunReport) {
    println!("  Steps:       {}", report.steps);
    println!("  Stop reason: {}", report.stop_reason);
    println!(
        "  Regs:        R0=0x{:08x} R1=0x{:08x} R2=0x{:08x} R3=0x{:08x}",
        report.r0, report.r1, report.r2, report.r3
    );
    println!(
        "               SP=0x{:08x} LR=0x{:08x} PC=0x{:08x}",
        report.sp, report.lr, report.pc
    );
    if let Some((pc, count)) = report.loop_pc {
        println!("  Loop PC:     0x{pc:08x} ({count} iterations)");
    }
    if let Some(fb) = report.fb_addr {
        println!("  Framebuffer: 0x{fb:08x} ({} frame updates)", report.fb_frame_count);
    }
    let milestones: Vec<&String> = report
        .rom_calls
        .iter()
        .filter(|l| {
            let low = l.to_ascii_lowercase();
            low.contains("[gpu]")
                || low.contains("lvgl")
                || low.contains("launcher")
                || low.contains("display")
                || low.contains("lcd")
                || low.contains("resfile")
                || low.contains("font")
                || low.contains("main")
                || low.contains("kriki")
                || low.contains("[disp]")
                || low.contains("app_manager")
        })
        .collect();
    if !milestones.is_empty() {
        println!("  UI/GPU milestones ({}):", milestones.len());
        for line in milestones.iter().take(40) {
            println!("    {line}");
        }
    }
    if report.stop_reason.contains("unicorn error") || report.stop_reason.contains("HardFault") {
        if !report.recent_pcs.is_empty() {
            let pcs: Vec<String> = report.recent_pcs.iter().map(|p| format!("0x{p:08x}")).collect();
            println!("  Recent PCs:  {}", pcs.join(" -> "));
        }
        if !report.lr_bytes.is_empty() {
            let hex: Vec<String> = report.lr_bytes.iter().map(|b| format!("{b:02x}")).collect();
            println!("  Bytes @LR-8: {}", hex.join(""));
        }
    }
    if !report.rom_calls.is_empty() {
        let mut dedup: Vec<(String, usize)> = Vec::new();
        for line in &report.rom_calls {
            if let Some(last) = dedup.last_mut() {
                if &last.0 == line {
                    last.1 += 1;
                    continue;
                }
            }
            dedup.push((line.clone(), 1));
        }
        println!(
            "  Mask ROM calls ({} total, {} grouped):",
            report.rom_calls.len(),
            dedup.len()
        );
        let filtered: Vec<(String, usize)> = dedup
            .into_iter()
            .filter(|(l, _)| {
                !l.contains("ADC read temperature error")
                    && !l.contains("Temp comp err")
                    && !l.contains("[pmu0][E][1003]")
                    && !l.contains("[os][E][1104]")
            })
            .collect();
        let skip = if std::env::var_os("KRONO_FULL_LOG").is_some() {
            0
        } else {
            filtered.len().saturating_sub(80)
        };
        if skip > 0 {
            println!("    ... ({skip} earlier entries omitted) ...");
        }
        for (line, count) in filtered.iter().skip(skip) {
            if *count > 1 {
                println!("    {line} (×{count})");
            } else {
                println!("    {line}");
            }
        }
    }
    if !report.auto_unblocks.is_empty() {
        println!("  MMIO auto-unblocks ({}):", report.auto_unblocks.len());
        for line in report.auto_unblocks.iter().take(16) {
            println!("    {line}");
        }
    }
    if !report.top_reads.is_empty() {
        println!("  Top MMIO reads:");
        for (addr, cnt) in &report.top_reads {
            println!("    0x{addr:08x} ({cnt:5}x)  {}", describe_addr(*addr));
        }
    }
    if !report.top_writes.is_empty() {
        println!("  Top MMIO writes:");
        for (addr, cnt) in &report.top_writes {
            println!("    0x{addr:08x} ({cnt:5}x)  {}", describe_addr(*addr));
        }
    }
    if !report.recent_mmio.is_empty() {
        println!("  Last {} MMIO accesses:", report.recent_mmio.len());
        for a in &report.recent_mmio {
            let op = if a.is_write { "W" } else { "R" };
            println!(
                "    [{op}{}] pc=0x{:08x} addr=0x{:08x} val=0x{:08x}  {}",
                a.size,
                a.pc,
                a.addr,
                a.value,
                describe_addr(a.addr)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_boot_exports_dac_audio_wav_file() {
        let mut raw = vec![0u8; 0x500];
        raw[0x200..0x204].copy_from_slice(&0x2ff0_4000u32.to_le_bytes());
        raw[0x204..0x208].copy_from_slice(&0x1000_0401u32.to_le_bytes());
        for i in 2..16 {
            let off = 0x200 + i * 4;
            raw[off..off + 4].copy_from_slice(&0x1000_0413u32.to_le_bytes());
        }
        // Enable DAC_0 DIGCTL & FIFOCTL, write two packed stereo PCM16 words, then spin.
        let halfwords: [u16; 12] = [
            0x4805, 0x2101, 0x6001, 0x2103, 0x6041, 0x4904,
            0x60c1, 0x4904, 0x6101, 0xe7fe, 0xbf00, 0xbf00,
        ];
        for (i, &hw) in halfwords.iter().enumerate() {
            raw[0x400 + i * 2..0x402 + i * 2].copy_from_slice(&hw.to_le_bytes());
        }
        for (i, &lit) in [0x4005_c000u32, 0x1234_5678, 0x9abc_def0].iter().enumerate() {
            raw[0x418 + i * 4..0x41c + i * 4].copy_from_slice(&lit.to_le_bytes());
        }
        let ota_bytes = OtaImage::pack_xip(&raw, "app.bin", 4058).expect("pack synthetic ota");
        let ota = OtaImage::parse(ota_bytes).expect("parse synthetic ota");
        let wav_path = std::env::temp_dir().join(format!(
            "krono_dac_wav_test_{}.wav",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&wav_path);
        let _ = run_boot_with_options_full(
            &ota,
            200,
            false,
            false,
            None,
            None,
            None,
            Some((&wav_path, 24_000)),
        )
        .expect("boot synthetic audio ota");
        let wav = std::fs::read(&wav_path).expect("read exported wav");
        let _ = std::fs::remove_file(&wav_path);
        assert_eq!(wav.len(), 52);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 24_000);
        assert_eq!(u32::from_le_bytes(wav[44..48].try_into().unwrap()), 0x1234_5678);
        assert_eq!(u32::from_le_bytes(wav[48..52].try_into().unwrap()), 0x9abc_def0);
    }
}
