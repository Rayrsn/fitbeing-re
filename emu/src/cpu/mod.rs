mod bus;
mod display;
mod engines;
mod exc;
mod hooks;
mod profile;
mod recomp;
mod runner;
mod vglite;

pub use runner::{print_report, run_boot_with_audio, run_function};
#[cfg(test)]
pub use runner::{run_boot_with_fb, run_boot_with_options};

use bus::SharedBus;
use display::{composite_view_surfaces_rgba, decode_rgb565_to_rgba};
use engines::{BtCmd, BtEngine, DeLayerSnapshot, GpuEngine, GpuJob};
use exc::{enter_exception, handle_exc_return};
use hooks::{attach_code_hook, attach_intr_hook};
use profile::FirmwareProfile;
use crate::flash::{NorFlashImage, Slot, VirtualFlash, NOR_FW0_SYS_OFFSET};
use crate::mmio::{describe_addr, MmioAccess, MmioState};
use crate::ota::{OtaImage, FLASH_BASE, SRAM_BASE, VTOR_ADDR};
use crate::rom::install_virtual_rom;
use anyhow::{anyhow, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
use unicorn_engine::{RegisterARM, Unicorn};

const ALIAS1_BASE: u64 = 0x0100_0000;
const ALIAS1_SIZE: u64 = 1024 * 1024;
const FLASH_SIZE: u64 = 4 * 1024 * 1024;
const NOR_XIP_BASE: u64 = 0x1200_0000;
const NOR_XIP_SIZE: u64 = 16 * 1024 * 1024;
const SRAM_SIZE: u64 = 2 * 1024 * 1024;
const PSRAM_UNCACHED_BASE: u64 = 0x3400_0000;
const PSRAM_UNCACHED_SIZE: u64 = 8 * 1024 * 1024;
const PSRAM_BASE: u64 = 0x3800_0000;
const PSRAM_SIZE: u64 = 8 * 1024 * 1024;
const MMIO_BASE: u64 = 0x4000_0000;
const MMIO_SIZE: u64 = 1024 * 1024;
const SCS_BASE: u64 = 0xe000_0000;
const SCS_SIZE: u64 = 1024 * 1024;
pub(super) const RETURN_SENTINEL: u64 = 0x103f_fffe;
pub(super) const MMIO_POLL_THRESHOLD: usize = 5_000;
// Higher than the real 2 MiB SPI NOR resource checksum loop (0x1f7df0 / 4 = 515,964 iterations).
pub(super) // Raised from 1M to 4M because block-level spin sampling sees 100% of tight 1-block loops
// (like the firmware's NOR/watchface checksum at 0x100f0e44, ~1M word iterations).
const CPU_SPIN_THRESHOLD: usize = 4_000_000;
const MAX_LOGS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BootStage {
    Bootloader,
    ZephyrInit,
    KernelReady,
    DisplayReady,
    Faulted,
}

#[derive(Debug)]
pub struct RunReport {
    pub steps: usize,
    pub stop_reason: String,
    pub r0: u32,
    pub r1: u32,
    pub r2: u32,
    pub r3: u32,
    pub sp: u32,
    pub lr: u32,
    pub pc: u32,
    pub loop_pc: Option<(u64, usize)>,
    pub rom_calls: Vec<String>,
    pub auto_unblocks: Vec<String>,
    pub recent_pcs: Vec<u64>,
    pub lr_bytes: Vec<u8>,
    pub fb_addr: Option<u64>,
    pub fb_frame_count: usize,
    pub top_reads: Vec<(u64, usize)>,
    pub top_writes: Vec<(u64, usize)>,
    pub recent_mmio: Vec<MmioAccess>,
}

#[derive(Default, Clone, Copy)]
pub(super) struct PcTracker {
    pub(super) last_step: usize,
    pub(super) streak: usize,
    pub(super) mmio_reads_in_streak: usize,
    pub(super) last_mmio_reads: usize,
}

#[derive(Default)]
pub(super) struct HookState {
    pub(super) burst_steps: usize,
    pub(super) total_steps: usize,
    pub(super) burst_limit: usize,
    pub(super) hard_fault_pc: Option<u64>,
    pub(super) pc_hits: HashMap<u64, PcTracker>,
    pub(super) stop_reason: Option<String>,
    pub(super) loop_pc: Option<(u64, usize)>,
    pub(super) rom_calls: Vec<String>,
    pub(super) recent_pcs: [u64; 8],
    pub(super) recent_pc_idx: usize,
    pub(super) in_handler: bool,
    pub(super) display_ready: bool,
    pub(super) bt_cpu_ready: bool,
    pub(super) bt_msg_injected: bool,
    pub(super) skip_oobe: bool,
    pub(super) simulated_pair: bool,
    pub(super) in_thumb_call: bool,
    pub(super) block_count: usize,
    pub(super) last_boot_tick_step: usize,
    pub(super) profile: FirmwareProfile,
    pub(super) pending_exception: Option<u32>,
    pub(super) recomp_enabled: bool,
}


struct AotHostCtx {
    mmio: *const Rc<RefCell<MmioState>>,
    gpu: *const Rc<RefCell<GpuEngine>>,
    bt: *const Rc<RefCell<BtEngine>>,
    bus: *const SharedBus,
}

extern "C" fn aot_mmio_read(
    ctx: *mut std::ffi::c_void,
    pc: u32,
    addr: u32,
    size: usize,
    out: *mut u32,
) -> u32 {
    let a = addr as u64;
    if !(MMIO_BASE..MMIO_BASE + MMIO_SIZE).contains(&a) && !(SCS_BASE..SCS_BASE + SCS_SIZE).contains(&a) {
        return 0;
    }
    let host = unsafe { &*(ctx as *const AotHostCtx) };
    let val = unsafe { &**host.mmio }.borrow_mut().read(pc as u64, a, size);
    unsafe { *out = val as u32 };
    1
}

extern "C" fn aot_mmio_write(
    ctx: *mut std::ffi::c_void,
    pc: u32,
    addr: u32,
    size: usize,
    val: u32,
) -> u32 {
    let a = addr as u64;
    if !(MMIO_BASE..MMIO_BASE + MMIO_SIZE).contains(&a) && !(SCS_BASE..SCS_BASE + SCS_SIZE).contains(&a) {
        return 0;
    }
    // Defer SCB->ICSR (`PendSV` / `SysTick` exception trigger) to the persistent AOT loop's
    // `EXIT_MMIO` handler so PendSV fires right after `basepri` clears without 100K-step delay.
    if a == 0xe000_ed04 {
        return 0;
    }
    let host = unsafe { &*(ctx as *const AotHostCtx) };
    unsafe {
        dispatch_mmio_write(&*host.mmio, &*host.gpu, &*host.bt, &*host.bus, pc as u64, a, size, val as u64);
        1
    }
}

/// Shared hardware MMIO write dispatcher used by both Unicorn's `mmio_map` and the native
/// Rust AOT `EXIT_MMIO` fast path so `DE`/`PATH_FILL`/`SDMA2`/`BT` jobs run identically.
fn dispatch_mmio_write(
    mmio: &Rc<RefCell<MmioState>>,
    gpu: &Rc<RefCell<GpuEngine>>,
    bt: &Rc<RefCell<BtEngine>>,
    bus: &SharedBus,
    pc: u64,
    addr: u64,
    size: usize,
    value: u64,
) {
    let mut mm = mmio.borrow_mut();
    let had_btc = mm.btc_irq_pending;
    mm.write(pc, addr, size, value);
    // Submit async hardware jobs immediately onto krono-gpu-de so they run in parallel
    // with the M4F until it reaches the IRQ 49 / IRQ 39 completion fence.
    if let Some((dst_addr, dst_stride, size, color)) = mm.de_fill_trigger.take() {
        let seq = gpu.borrow_mut().alloc_seq();
        gpu.borrow().submit(GpuJob::DeFill {
            seq,
            dst_addr,
            dst_stride,
            size,
            color,
        });
    }
    if let Some((wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl)) =
        mm.de_wb_trigger.take()
    {
        let ctl1 = mm.regs.get(&0x4006_c024).copied().unwrap_or(0) as u32;
        let abmp_ctl = mm.regs.get(&0x4006_c340).copied().unwrap_or(0) as u32;
        let sc_sz = mm.regs.get(&0x4006_c600).copied().unwrap_or(0) as u32;
        let sc_step = mm.regs.get(&0x4006_c604).copied().unwrap_or(0) as u32;
        let sc_ph = mm.regs.get(&0x4006_c608).copied().unwrap_or(0) as u32;
        let mut layers = [DeLayerSnapshot::default(); 3];
        for (idx, base) in [0x4006_c100u64, 0x4006_c200, 0x4006_c700]
            .into_iter()
            .enumerate()
        {
            layers[idx] = DeLayerSnapshot {
                pos: mm.regs.get(&(base + 0x00)).copied().unwrap_or(0) as u32,
                size: mm.regs.get(&(base + 0x04)).copied().unwrap_or(0) as u32,
                addr: mm.regs.get(&(base + 0x08)).copied().unwrap_or(0) as u32,
                stride: mm.regs.get(&(base + 0x0c)).copied().unwrap_or(0) as u32,
                len: mm.regs.get(&(base + 0x10)).copied().unwrap_or(0) as u32,
                def_color: mm.regs.get(&(base + 0x1c)).copied().unwrap_or(0) as u32,
            };
        }
        let seq = gpu.borrow_mut().alloc_seq();
        gpu.borrow().submit(GpuJob::DeComposite {
            seq,
            wb_addr,
            wb_stride,
            fill_pos,
            fill_size,
            fill_color,
            ctl,
            ctl1,
            abmp_ctl,
            sc_sz,
            sc_step,
            sc_ph,
            layers,
        });
    }
    if let Some((ctl, dst, src, len)) = mm.sdma2_trigger.take() {
        let line_len = mm.regs.get(&0x4007_8c20).copied().unwrap_or(0) as u32;
        let line_cnt = mm.regs.get(&0x4007_8c24).copied().unwrap_or(0) as u32;
        let src_str = mm.regs.get(&0x4007_8c28).copied().unwrap_or(line_len as u64) as u32;
        let dst_str = mm.regs.get(&0x4007_8c2c).copied().unwrap_or(line_len as u64) as u32;
        let fill_c0 = mm.regs.get(&0x4007_8d00).copied().unwrap_or(0) as u32;
        let dst_cpu = display::dma_to_cpu_addr(dst);
        let src_cpu = display::dma_to_cpu_addr(src);
        let row_bytes = 466 * 2;
        let fb_bytes = (466 * 466 * 2) as u64;
        if (0x3800_0000..0x3880_0000).contains(&dst_cpu)
            && ((0x2ff0_0000..0x3010_0000).contains(&src_cpu)
                || (0x3800_0000..0x3880_0000).contains(&src_cpu))
            && src != 0
            && len > 0
        {
            let is_linear = (ctl & 0x0100_0000) == 0;
            let is_full_row = (len as usize) % row_bytes == 0;
            let inside_cur = mm
                .psram_fb_addr
                .map(|b| dst_cpu >= b && dst_cpu < b + fb_bytes)
                .unwrap_or(false);
            if is_linear && is_full_row {
                if !inside_cur {
                    mm.psram_fb_addr = Some(dst_cpu);
                }
                mm.psram_fb_seq += 1;
            } else if !is_linear && inside_cur {
                mm.psram_fb_seq += 1;
            }
        }
        let seq = gpu.borrow_mut().alloc_seq();
        gpu.borrow().submit(GpuJob::Sdma2 {
            seq,
            ctl,
            dst,
            src,
            len,
            line_len,
            line_cnt,
            src_str,
            dst_str,
            fill_c0,
        });
    }
    if !had_btc && mm.btc_irq_pending {
        // Defer IRQ assertion to krono-bt-cpu thread (real async dual-core handshake).
        mm.btc_irq_pending = false;
        bt.borrow().send(BtCmd::ResetReleased);
    }
    if let Some((cmd_addr, len)) = mm.btc_hci_trigger.take() {
        if let Some(pkt) = bus.mem_read_vec(cmd_addr as u64, len as usize) {
            let evt_addr = mm.btc_hci_evt_addr;
            if pkt.first() == Some(&0x02) {
                bt.borrow().send(BtCmd::AclData(pkt));
            } else {
                bt.borrow().send(BtCmd::HciCmd(pkt));
            }
            if evt_addr != 0 {
                // Wait briefly for krono-bt-cpu to deliver the matching H4 Command Complete event.
                let mut got = None;
                for i in 0..70 {
                    if let Some(evt) = bt.borrow().pop_hci_event() {
                        got = Some(evt);
                        break;
                    }
                    if i < 20 {
                        std::thread::yield_now();
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                }
                if let Some(evt) = got {
                    let _ = bus.mem_write(evt_addr as u64, &evt);
                    let adv = bt.borrow().adv_enabled.load(std::sync::atomic::Ordering::Acquire);
                    if mm.auto_events.len() < 64 {
                        mm.auto_events.push(format!("[BT-HCI] evt={}B adv={adv}", evt.len()));
                    }
                }
            }
        }
    }
    if let Some((cmd_addr, qwords)) = mm.vglite_cmd_trigger.take() {
        if let Some(sum) = vglite::execute_vglite_submission(bus, cmd_addr, qwords) {
            if mm.auto_events.len() < 64 {
                mm.auto_events.push(format!(
                    "[VGLITE] cmdbuf @ 0x{cmd_addr:08x} ({qwords} qw): cmds={} states={} draws={} px={} ended={}",
                    sum.cmds, sum.states, sum.draws, sum.pixels_written, sum.ended
                ));
            }
        }
    }
}

/// Executes a single MMIO load/store directly against `MmioState` from pure-Rust AOT state
/// without bouncing back into Unicorn or syncing CPU registers.
fn try_emulate_mmio_insn(
    cpu: &mut crate::recomp::cpu::CpuState,
    bus: &SharedBus,
    mmio: &Rc<RefCell<MmioState>>,
    gpu: &Rc<RefCell<GpuEngine>>,
    bt: &Rc<RefCell<BtEngine>>,
) -> bool {
    use crate::recomp::thumb::{decode, InsnKind, MemSize};
    let addr = cpu.fault_addr as u64;
    let is_mmio = (MMIO_BASE..MMIO_BASE + MMIO_SIZE).contains(&addr)
        || (SCS_BASE..SCS_BASE + SCS_SIZE).contains(&addr);
    if !is_mmio {
        return false;
    }
    let pc = cpu.r[15] & !1;
    let mut ibuf = [0u8; 4];
    if !bus.mem_read(pc as u64, &mut ibuf) {
        return false;
    }
    let Ok(insn) = decode(pc, &ibuf) else {
        return false;
    };
    let size_bytes = |s: MemSize| match s {
        MemSize::B | MemSize::Sb => 1usize,
        MemSize::H | MemSize::Sh => 2usize,
        MemSize::W => 4usize,
    };
    let read_val = |s: MemSize, v: u64| -> u32 {
        match s {
            MemSize::B => (v & 0xff) as u32,
            MemSize::Sb => ((v as u8) as i8) as i32 as u32,
            MemSize::H => (v & 0xffff) as u32,
            MemSize::Sh => ((v as u16) as i16) as i32 as u32,
            MemSize::W => v as u32,
        }
    };
    match insn.kind {
        InsnKind::LoadImm { size, rt, rn, imm, index, wback } if rt < 15 => {
            let base = if rn == 15 { (pc + 4) & !3 } else { cpu.r[rn as usize] };
            let off = base.wrapping_add(imm as u32);
            let ea = if index { off } else { base };
            if ea != cpu.fault_addr {
                return false;
            }
            let val = mmio.borrow_mut().read(pc as u64, addr, size_bytes(size));
            cpu.r[rt as usize] = read_val(size, val);
            if wback && rt != rn {
                cpu.r[rn as usize] = off;
            }
            cpu.r[15] = pc.wrapping_add(insn.len as u32);
            cpu.steps += 1;
            true
        }
        InsnKind::StoreImm { size, rt, rn, imm, index, wback } => {
            let base = if rn == 15 { (pc + 4) & !3 } else { cpu.r[rn as usize] };
            let off = base.wrapping_add(imm as u32);
            let ea = if index { off } else { base };
            if ea != cpu.fault_addr {
                return false;
            }
            let val = cpu.r[rt as usize] as u64;
            dispatch_mmio_write(mmio, gpu, bt, bus, pc as u64, addr, size_bytes(size), val);
            if wback {
                cpu.r[rn as usize] = off;
            }
            cpu.r[15] = pc.wrapping_add(insn.len as u32);
            cpu.steps += 1;
            true
        }
        InsnKind::LoadReg { size, rt, rn, rm, shift } if rt < 15 => {
            let ea = cpu.r[rn as usize].wrapping_add(cpu.r[rm as usize] << shift);
            if ea != cpu.fault_addr {
                return false;
            }
            let val = mmio.borrow_mut().read(pc as u64, addr, size_bytes(size));
            cpu.r[rt as usize] = read_val(size, val);
            cpu.r[15] = pc.wrapping_add(insn.len as u32);
            cpu.steps += 1;
            true
        }
        InsnKind::StoreReg { size, rt, rn, rm, shift } => {
            let ea = cpu.r[rn as usize].wrapping_add(cpu.r[rm as usize] << shift);
            if ea != cpu.fault_addr {
                return false;
            }
            let val = cpu.r[rt as usize] as u64;
            dispatch_mmio_write(mmio, gpu, bt, bus, pc as u64, addr, size_bytes(size), val);
            cpu.r[15] = pc.wrapping_add(insn.len as u32);
            cpu.steps += 1;
            true
        }
        _ => false,
    }
}

pub(in crate::cpu) fn setup_unicorn(
    ota: &OtaImage,
) -> Result<(
    Unicorn<'static, ()>,
    Rc<RefCell<MmioState>>,
    Rc<RefCell<Option<NorFlashImage>>>,
    Rc<RefCell<GpuEngine>>,
    Rc<RefCell<BtEngine>>,
    SharedBus,
)> {
    setup_unicorn_with_nor(ota, None)
}

pub(in crate::cpu) fn setup_unicorn_with_nor(
    ota: &OtaImage,
    nor_path: Option<&std::path::Path>,
) -> Result<(
    Unicorn<'static, ()>,
    Rc<RefCell<MmioState>>,
    Rc<RefCell<Option<NorFlashImage>>>,
    Rc<RefCell<GpuEngine>>,
    Rc<RefCell<BtEngine>>,
    SharedBus,
)> {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS)
        .map_err(|e| anyhow!("failed to create Unicorn ARM Cortex-M4F: {e:?}"))?;

    let xip = ota.zephyr_xip_bytes();

    // Primary Flash XIP mapping: file offset 0x006c -> 0x1000_0000 (VTOR at 0x1000_0200)
    uc.mem_map(FLASH_BASE, FLASH_SIZE, Prot::READ | Prot::EXEC)
        .map_err(|e| anyhow!("mem_map Flash failed: {e:?}"))?;
    let copy_len = xip.len().min(FLASH_SIZE as usize);
    uc.mem_write(FLASH_BASE, &xip[..copy_len])
        .map_err(|e| anyhow!("mem_write Flash failed: {e:?}"))?;

    // Virtual ATS3085S Mask ROM at 0x0000_0000 (function table @ 0x0000_7000, stubs @ 0x0000_8000)
    install_virtual_rom(&mut uc)?;

    // Low alias of Flash XIP vector/ROM area for early boot accesses prior to VTOR relocation
    uc.mem_map(ALIAS1_BASE, ALIAS1_SIZE, Prot::READ | Prot::EXEC)
        .map_err(|e| anyhow!("mem_map alias 0x0100_0000 failed: {e:?}"))?;
    let a1_len = xip.len().min(ALIAS1_SIZE as usize);
    uc.mem_write(ALIAS1_BASE, &xip[..a1_len])
        .map_err(|e| anyhow!("mem_write alias 0x0100_0000 failed: {e:?}"))?;

    let loaded_nor = match nor_path {
        Some(p) => {
            let mut img = NorFlashImage::from_image_file(p)
                .ok_or_else(|| anyhow!("failed to load persistent NOR image {}", p.display()))?;
            // Overlay active fw0_sys with the OTA image being booted so XIP stays coherent.
            let fw_start = NOR_FW0_SYS_OFFSET as usize;
            let fw_len = xip.len().min(0x0021_0000);
            if fw_start + fw_len <= img.data.len() {
                img.data[fw_start..fw_start + fw_len].copy_from_slice(&xip[..fw_len]);
                img.loaded_parts.push(("fw0_sys(ota)", NOR_FW0_SYS_OFFSET, fw_len));
            }
            Some(img)
        }
        None => NorFlashImage::load_default(ota),
    };
    let nor = Rc::new(RefCell::new(loaded_nor));
    let nor_snapshot = nor.borrow().as_ref().map(|img| img.data.clone());
    let shared_bus = SharedBus::new(xip[..copy_len].to_vec(), nor_snapshot)?;

    // Map host-backed zero-copy SRAM and PSRAM so krono-gpu-de executes DE/PATH_FILL/SDMA2
    // asynchronously in parallel with the Cortex-M4F (matching real ATS3085S silicon).
    unsafe {
        uc.mem_map_ptr(
            SRAM_BASE,
            SRAM_SIZE,
            Prot::ALL,
            shared_bus.sram.as_mut_ptr() as *mut std::ffi::c_void,
        )
        .map_err(|e| anyhow!("mem_map_ptr SRAM failed: {e:?}"))?;
        uc.mem_map_ptr(
            PSRAM_BASE,
            PSRAM_SIZE,
            Prot::ALL,
            shared_bus.psram.as_mut_ptr() as *mut std::ffi::c_void,
        )
        .map_err(|e| anyhow!("mem_map_ptr PSRAM failed: {e:?}"))?;
        uc.mem_map_ptr(
            PSRAM_UNCACHED_BASE,
            PSRAM_UNCACHED_SIZE,
            Prot::ALL,
            shared_bus.psram.as_mut_ptr() as *mut std::ffi::c_void,
        )
        .map_err(|e| anyhow!("mem_map_ptr uncached PSRAM alias failed: {e:?}"))?;
    }
    uc.mem_map(0x3100_0000, 64 * 1024, Prot::ALL)
        .map_err(|e| anyhow!("mem_map trace SRAM failed: {e:?}"))?;

    let gpu_engine = Rc::new(RefCell::new(GpuEngine::spawn(shared_bus.clone())));
    let bt_engine = Rc::new(RefCell::new(BtEngine::spawn()));
    let mmio = Rc::new(RefCell::new(MmioState::new()));

    // Actions MMIO 0x4000_0000..0x4010_0000
    let m_r = Rc::clone(&mmio);
    let m_w = Rc::clone(&mmio);
    let g_w = Rc::clone(&gpu_engine);
    let b_w = Rc::clone(&bt_engine);
    let bus_w = shared_bus.clone();
    uc.mmio_map(
        MMIO_BASE,
        MMIO_SIZE,
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize| -> u64 {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            m_r.borrow_mut().read(pc, MMIO_BASE + offset, size)
        }),
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize, value: u64| {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            dispatch_mmio_write(&m_w, &g_w, &b_w, &bus_w, pc, MMIO_BASE + offset, size, value);
        }),
    )
    .map_err(|e| anyhow!("mmio_map Actions MMIO failed: {e:?}"))?;

    // ARM Cortex-M4 SCS 0xE000_0000..0xE010_0000
    let s_r = Rc::clone(&mmio);
    let s_w = Rc::clone(&mmio);
    uc.mmio_map(
        SCS_BASE,
        SCS_SIZE,
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize| -> u64 {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            s_r.borrow_mut().read(pc, SCS_BASE + offset, size)
        }),
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize, value: u64| {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            s_w.borrow_mut().write(pc, SCS_BASE + offset, size, value);
        }),
    )
    .map_err(|e| anyhow!("mmio_map SCS failed: {e:?}"))?;

    if let Some(ref img) = *nor.borrow() {
        // Map coherent zero-copy 16 MiB SPI NOR XIP window at 0x1200_0000..0x1300_0000 (slot=7 mapping).
        if let Some(ref nor_mem) = shared_bus.nor {
            unsafe {
                uc.mem_map_ptr(
                    NOR_XIP_BASE,
                    NOR_XIP_SIZE,
                    Prot::READ | Prot::WRITE,
                    nor_mem.as_mut_ptr() as *mut std::ffi::c_void,
                )
                .map_err(|e| anyhow!("mem_map_ptr NOR XIP failed: {e:?}"))?;
            }
        } else {
            uc.mem_map(NOR_XIP_BASE, NOR_XIP_SIZE, Prot::READ | Prot::WRITE)
                .map_err(|e| anyhow!("mem_map NOR XIP failed: {e:?}"))?;
            uc.mem_write(NOR_XIP_BASE, &img.data)
                .map_err(|e| anyhow!("mem_write NOR XIP failed: {e:?}"))?;
        }
        // Mirror fw0_sdfs (NOR 0x0023_4000, size 0xa000) into XIP slot 0x1021_0000
        // (right after the 0x21_0000 fw0_sys partition) so bt_drv finds bttbl.bin/bt_pth.bin/bt_rf.bin.
        let sdfs_src = 0x0023_4000usize;
        let sdfs_len = 0x0000_a000usize;
        if sdfs_src + sdfs_len <= img.data.len() {
            let _ = uc.mem_write(FLASH_BASE + 0x0021_0000, &img.data[sdfs_src..sdfs_src + sdfs_len]);
        }
        // Place ACPT partition table at the top of virtual PSRAM (0x387f_f000, outside .ramfunc/.bss)
        // and populate the bootloader handoff words read by 0x1017d4e4 / 0x100d6b28.
        let tbl_addr: u32 = 0x387f_f000;
        let _ = uc.mem_write(tbl_addr as u64, img.part_table_bytes());
        let _ = uc.mem_write(0x2ff6_0004, &tbl_addr.to_le_bytes());
        let _ = uc.mem_write(0x2ff6_0008, &NOR_FW0_SYS_OFFSET.to_le_bytes());
    }

    Ok((uc, mmio, nor, gpu_engine, bt_engine, shared_bus))
}


pub struct EmulatorSession {
    pub ota: OtaImage,
    pub flash: VirtualFlash,
    pub staged_slot: Option<Slot>,
    pub boot_checks: Vec<(&'static str, bool, String)>,
    pub boot_ok: bool,
    pub boot_stage: BootStage,
    pub idle_wfi_hits: usize,
    pub total_steps: usize,
    pub pc: u64,
    pub stop_reason: Option<String>,
    pub loop_pc: Option<(u64, usize)>,
    pub running: bool,
    pub logs: Vec<String>,
    uc: Unicorn<'static, ()>,
    mmio: Rc<RefCell<MmioState>>,
    hook_state: Rc<RefCell<HookState>>,
    gpu_engine: Rc<RefCell<GpuEngine>>,
    bt_engine: Rc<RefCell<BtEngine>>,
    /// Host-backed SRAM/PSRAM kept alive strictly longer than `uc` (dropped after `uc`).
    _shared_bus: SharedBus,
    nor_rc: Rc<RefCell<Option<NorFlashImage>>>,
    nor_backing_path: Option<std::path::PathBuf>,
    aot_engine: Option<crate::recomp::runtime::AotEngine>,
    aot_cpu: crate::recomp::cpu::CpuState,
    last_logged_mmio: usize,
}

impl EmulatorSession {
    #[cfg(test)]
    pub fn new(ota: OtaImage) -> Result<Self> {
        Self::new_with_nor(ota, None)
    }

    pub fn new_with_nor(ota: OtaImage, nor_path: Option<std::path::PathBuf>) -> Result<Self> {
        let (boot_ok, boot_checks) = ota.verify();
        let mut flash = VirtualFlash::default_btalk3_gps();
        let mut logs = Vec::new();
        logs.push(format!(
            "[BOOT] Loaded OTA image ({} bytes, dev_id={} / 0x{:04x})",
            ota.raw.len(),
            ota.dev_id,
            ota.dev_id
        ));
        logs.push(format!(
            "[BOOT] Outer magic=0x{:08x}, CRC-32 header=0x{:08x} computed=0x{:08x}",
            ota.magic, ota.header_crc, ota.computed_crc
        ));
        let staged_slot = match flash.stage_ota(&ota) {
            Ok(slot) => {
                logs.push(format!("[FLASH] Staged zephyr.bin to {:?} (active={:?})", slot, flash.active_slot));
                Some(slot)
            }
            Err(e) => {
                logs.push(format!("[FLASH] REJECTED: {e}"));
                None
            }
        };

        let (mut uc, mmio, nor, gpu_engine, bt_engine, shared_bus) =
            setup_unicorn_with_nor(&ota, nor_path.as_deref())?;
        if let Some(ref img) = *nor.borrow() {
            logs.push(format!(
                "[FLASH] Mounted real 16 MiB SPI NOR dump ({} partitions)",
                img.loaded_parts.len()
            ));
        }
        uc.reg_write(RegisterARM::SP, ota.vectors.initial_sp as u64)
            .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
        uc.reg_write(RegisterARM::MSP, ota.vectors.initial_sp as u64)
            .map_err(|e| anyhow!("reg_write MSP failed: {e:?}"))?;
        uc.reg_write(RegisterARM::LR, 0xffff_ffff)
            .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

        let reset = ota.vectors.reset_handler as u64;
        let hf = (ota.vectors.hard_fault & !1) as u64;
        let profile = FirmwareProfile::detect(ota.zephyr_xip_bytes());
        let hook_state = Rc::new(RefCell::new(HookState {
            hard_fault_pc: Some(hf),
            profile,
            recomp_enabled: true,
            ..Default::default()
        }));
        attach_code_hook(
            &mut uc,
            Rc::clone(&hook_state),
            Rc::clone(&mmio),
            Rc::clone(&nor),
            Rc::clone(&gpu_engine),
            Rc::clone(&bt_engine),
            shared_bus.clone(),
        )?;
        attach_intr_hook(&mut uc, Rc::clone(&hook_state))?;

        logs.push(format!(
            "[CPU] XIP mapped 0x{:08x}..0x{:08x} (file+0x006c), VTOR=0x{:08x}",
            FLASH_BASE,
            FLASH_BASE + ota.zephyr_xip_bytes().len().min(FLASH_SIZE as usize) as u64,
            VTOR_ADDR
        ));
        logs.push(format!(
            "[CPU] Ready at Reset_Handler=0x{:08x}, SP=0x{:08x}",
            reset, ota.vectors.initial_sp
        ));

        let (nor_ptr, nor_len) = (shared_bus.nor_ptr(), shared_bus.nor_len());
        let aot_cpu = crate::recomp::cpu::CpuState {
            r: [0; 16],
            n: 0, z: 0, c: 0, v: 0,
            primask: 0, basepri: 0, control: 0,
            msp: 0, psp: 0,
            it_state: 0,
            steps: 0, budget: 0,
            exit_reason: 0, fault_addr: 0,
            sram: shared_bus.sram.as_mut_ptr(),
            psram: shared_bus.psram.as_mut_ptr(),
            flash: shared_bus.flash_ro.as_ptr(),
            flash_len: shared_bus.flash_ro.len(),
            nor: nor_ptr,
            nor_len,
            host_ctx: std::ptr::null_mut(),
            mmio_read: Some(aot_mmio_read),
            mmio_write: Some(aot_mmio_write),
            s: [0; 32],
            ipsr: 0,
        };
        Ok(Self {
            ota,
            flash,
            staged_slot,
            boot_checks,
            boot_ok,
            boot_stage: BootStage::Bootloader,
            idle_wfi_hits: 0,
            total_steps: 0,
            pc: reset,
            stop_reason: None,
            loop_pc: None,
            running: false,
            logs,
            uc,
            mmio,
            hook_state,
            gpu_engine,
            bt_engine,
            _shared_bus: shared_bus,
            nor_rc: nor,
            nor_backing_path: nor_path,
            aot_engine: None,
            aot_cpu,
            last_logged_mmio: 0,
        })
    }

    /// Flushes in-memory SPI NOR modifications back to `--nor <img_path>` when configured.
    pub fn save_nor(&self) -> std::io::Result<bool> {
        if let Some(ref path) = self.nor_backing_path {
            if let Some(ref img) = *self.nor_rc.borrow() {
                img.save_to_file(path)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Loads a prebuilt cached pure-Rust AOT module (`libkrono_aot_v106_full.so` or `KRONO_AOT_SO`)
    /// if present on disk, with instant Unicorn fallback when absent.
    pub fn enable_aot_cached(&mut self) -> bool {
        if self.aot_engine.is_some() {
            return true;
        }
        let custom = std::env::var_os("KRONO_AOT_SO").map(std::path::PathBuf::from);
        let candidates = [
            custom,
            Some(std::path::PathBuf::from("/tmp/opencode/libkrono_aot_v106_full.so")),
        ];
        for path in candidates.into_iter().flatten() {
            if path.exists() {
                if let Some(engine) = crate::recomp::runtime::AotEngine::load_so(&path) {
                    self.push_log(format!(
                        "[AOT] Loaded native Rust AOT engine ({})",
                        path.display()
                    ));
                    self.aot_engine = Some(engine);
                    return true;
                }
            }
        }
        false
    }

    pub fn acpt_entries(&self) -> Vec<crate::flash::AcptEntry> {
        let mut buf = vec![0u8; 0x1000];
        if !self._shared_bus.mem_read(NOR_XIP_BASE + crate::flash::NOR_FW0_PARA_OFFSET as u64, &mut buf) {
            return Vec::new();
        }
        let mut full = vec![0xffu8; 0x2000];
        full[0x1000..0x2000].copy_from_slice(&buf);
        crate::flash::NorFlashImage { data: full, loaded_parts: Vec::new() }.parse_acpt_table()
    }

    pub fn aot_active(&self) -> bool {
        self.aot_engine.is_some()
    }

    /// Builds (or loads cached) pure-Rust AOT module covering the signature-resolved UI runtime
    /// entry points, keeping all hooked PCs delegated to Unicorn for exact parity.
    #[allow(dead_code)]
    pub(crate) fn enable_aot_for_profile(&mut self) -> Option<(usize, usize)> {
        let p = self.hook_state.borrow().profile;
        let mut entries = Vec::new();
        for opt in [
            p.lvgl_task_handler_addr,
            p.ui_vsync_cb_addr,
            p.go_home_addr,
            p.open_app_list_addr,
            p.open_workouts_addr,
            p.lv_obj_get_style_prop_addr,
        ] {
            if let Some(a) = opt {
                entries.push(a as u32);
            }
        }
        if entries.is_empty() {
            return None;
        }
        let mut hooks = std::collections::BTreeSet::new();
        for opt in [
            p.sw_lz4_addr,
            p.sw_memcpy_addr,
            p.k_thread_priority_set_addr,
            p.gui_thread_check_addr,
            p.ble_is_connected_addr,
            p.bind_is_bound_call,
            p.surface_get_draw_buf_hook,
            p.plate_dial_ctx_hook,
            p.res_file_check_ret,
        ] {
            if let Some(a) = opt {
                hooks.insert((a & !1) as u32);
            }
        }
        let engine = crate::recomp::runtime::AotEngine::build_cached(
            &self._shared_bus.flash_ro,
            FLASH_BASE as u32,
            (FLASH_BASE + 0x001c_0000) as u32,
            &entries,
            &hooks,
            RETURN_SENTINEL as u32,
            "v106_ui",
        )?;
        let stats = (engine.lifted_funcs, engine.lifted_insns);
        self.aot_engine = Some(engine);
        Some(stats)
    }

    fn update_boot_stage(&mut self, line: &str) {
        if self.boot_stage == BootStage::Faulted {
            return;
        }
        if line.contains("Booting Zephyr OS") && self.boot_stage < BootStage::ZephyrInit {
            self.boot_stage = BootStage::ZephyrInit;
        } else if line.contains("uart:~$") && self.boot_stage < BootStage::KernelReady {
            self.boot_stage = BootStage::KernelReady;
        } else if line.contains("[GPU] power on") && self.boot_stage < BootStage::DisplayReady {
            self.boot_stage = BootStage::DisplayReady;
            self.hook_state.borrow_mut().display_ready = true;
        }
    }

    fn push_log(&mut self, line: String) {
        self.update_boot_stage(&line);
        if self.logs.len() >= MAX_LOGS {
            self.logs.remove(0);
        }
        self.logs.push(line);
    }

    pub fn step_n(&mut self, max_steps: usize) -> Result<()> {
        if max_steps == 0 || !self.boot_ok {
            return Ok(());
        }
        if self.stop_reason.is_some() {
            self.running = false;
            return Ok(());
        }

        {
            let mut st = self.hook_state.borrow_mut();
            st.burst_steps = 0;
            st.burst_limit = max_steps;
            st.stop_reason = None;
            st.loop_pc = None;
        }

        let mut cur_pc = self.pc;
        let mut emu_res = Ok(());
        let mut exc_iters = 0usize;
        loop {
            let (remaining, already_stopped) = {
                let st = self.hook_state.borrow();
                (st.burst_limit.saturating_sub(st.burst_steps), st.stop_reason.is_some())
            };
            if remaining == 0 || already_stopped {
                break;
            }
            emu_res = self.uc.emu_start(cur_pc | 1, 0xffff_fffe, 0, remaining);
            cur_pc = self.uc.reg_read(RegisterARM::PC).unwrap_or(cur_pc);

            let pending = self.hook_state.borrow_mut().pending_exception.take();
            if let Some(exc_num) = pending {
                exc_iters += 1;
                if exc_iters > 20_000 {
                    self.hook_state.borrow_mut().stop_reason = Some(format!(
                        "excessive exception transitions ({exc_iters}) @ 0x{cur_pc:08x}"
                    ));
                    break;
                }
                let vtor = self.mmio.borrow().vtor;
                match enter_exception(&mut self.uc, vtor, exc_num) {
                    Ok(handler) => {
                        if exc_iters <= 20 {
                            self.hook_state.borrow_mut().rom_calls.push(format!(
                                "[EXC] enter {exc_num} from 0x{cur_pc:08x} -> 0x{handler:08x}"
                            ));
                        }
                        self.hook_state.borrow_mut().in_handler = true;
                        cur_pc = handler;
                        continue;
                    }
                    Err(e) => {
                        emu_res = Err(unicorn_engine::unicorn_const::uc_error::EXCEPTION);
                        self.push_log(format!("[FAULT] enter_exception({exc_num}): {e}"));
                        break;
                    }
                }
            }

            if (cur_pc & 0xffff_ffe0) == 0xffff_ffe0 {
                exc_iters += 1;
                if exc_iters > 20_000 {
                    self.hook_state.borrow_mut().stop_reason = Some(format!(
                        "excessive exception transitions ({exc_iters}) @ 0x{cur_pc:08x}"
                    ));
                    break;
                }
                let lr_val = self.uc.reg_read(RegisterARM::LR).unwrap_or(cur_pc);
                let exc_ret = if (lr_val & 0xffff_ffe0) == 0xffff_ffe0 { lr_val } else { cur_pc };
                match handle_exc_return(&mut self.uc, exc_ret) {
                    Ok(ret_pc) => {
                        if exc_iters <= 20 {
                            self.hook_state.borrow_mut().rom_calls.push(format!(
                                "[EXC] ret 0x{cur_pc:08x} -> 0x{ret_pc:08x}"
                            ));
                        }
                        self.hook_state.borrow_mut().in_handler = false;
                        cur_pc = ret_pc;
                        emu_res = Ok(());
                        continue;
                    }
                    Err(e) => {
                        self.push_log(format!("[FAULT] EXC_RETURN 0x{cur_pc:08x}: {e}"));
                        break;
                    }
                }
            }
            if emu_res.is_ok()
                && remaining > 0
                && cur_pc != 0xffff_fffe
                && self.hook_state.borrow().stop_reason.is_none()
            {
                let mut insn = [0u8; 2];
                let was_wfi = self.uc.mem_read(cur_pc.saturating_sub(2), &mut insn).is_ok()
                    && insn == [0x30, 0xbf];
                let in_handler = self.hook_state.borrow().in_handler;
                let primask = self.uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
                let basepri = self.uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
                let timer_enabled = (self.mmio.borrow().nvic_iser0 & (1 << 2)) != 0;
                let gpio_irq_pending = self.mmio.borrow().gpio_irq_pending;
                if was_wfi && !in_handler && (timer_enabled || gpio_irq_pending) {
                    let is_custom_os = self.hook_state.borrow().profile.sw_memcpy_addr.is_none();
                    let display_ready = self.boot_stage == BootStage::DisplayReady
                        || (is_custom_os && self.mmio.borrow().psram_fb_addr.is_some())
                        || self
                            .hook_state
                            .borrow()
                            .rom_calls
                            .iter()
                            .any(|l| l.contains("[GPU] power on"));
                    if display_ready {
                        if is_custom_os && self.boot_stage != BootStage::DisplayReady {
                            self.boot_stage = BootStage::DisplayReady;
                        }
                        self.idle_wfi_hits += 1;
                        self.hook_state.borrow_mut().pc_hits.clear();
                        let fire_te = self.idle_wfi_hits % 16 == 0
                            && (self.mmio.borrow().nvic_iser1 & (1 << (43 - 32))) != 0;
                        let vtor = {
                            let mut mm = self.mmio.borrow_mut();
                            mm.advance_timer(32_000);
                            mm.regs
                                .entry(0x4000_c100)
                                .and_modify(|v| *v |= 0x4)
                                .or_insert(0x4);
                            if fire_te {
                                mm.regs
                                    .entry(0x4006_4048)
                                    .and_modify(|v| *v |= 0x20)
                                    .or_insert(0x20);
                                mm.lcdc_irq_pending = true;
                            }
                            if primask != 0 || basepri != 0 {
                                mm.timer0_irq_pending = true;
                            }
                            mm.vtor
                        };
                        if primask == 0 && basepri == 0 {
                            let gpio_enabled = (self.mmio.borrow().nvic_iser1 & (1 << (37 - 32))) != 0;
                            let exc = if gpio_irq_pending && gpio_enabled {
                                self.mmio.borrow_mut().gpio_irq_pending = false;
                                53 // IRQ 37 (GPIOA/GPIOB touch, buttons, crown)
                            } else if fire_te {
                                self.mmio.borrow_mut().lcdc_irq_pending = false;
                                59 // IRQ 43 (LCDC TE VSync, ~60 Hz)
                            } else {
                                18 // IRQ 2 (TIMER0)
                            };
                            if let Ok(handler) = enter_exception(&mut self.uc, vtor, exc) {
                                self.hook_state.borrow_mut().in_handler = true;
                                cur_pc = handler;
                            }
                        }
                        break;
                    }
                    exc_iters += 1;
                    if exc_iters > 20_000 {
                        self.hook_state.borrow_mut().stop_reason = Some(format!(
                            "excessive exception transitions ({exc_iters}) @ 0x{cur_pc:08x}"
                        ));
                        break;
                    }
                    let vtor = {
                        let mut mm = self.mmio.borrow_mut();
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
                        if let Ok(handler) = enter_exception(&mut self.uc, vtor, 18) {
                            self.hook_state.borrow_mut().in_handler = true;
                            cur_pc = handler;
                            continue;
                        }
                    } else {
                        continue;
                    }
                }
            }
            break;
        }
        self.pc = cur_pc;

        let (burst_steps, hook_stop, hook_loop, rom_calls) = {
            let mut st = self.hook_state.borrow_mut();
            let calls = std::mem::take(&mut st.rom_calls);
            (st.burst_steps, st.stop_reason.clone(), st.loop_pc, calls)
        };
        self.total_steps += burst_steps;

        for line in rom_calls {
            self.push_log(line);
        }

        let auto_events: Vec<String> = std::mem::take(&mut self.mmio.borrow_mut().auto_events);
        for line in auto_events {
            self.push_log(line);
        }

        if let Some(reason) = hook_stop {
            self.stop_reason = Some(reason.clone());
            self.loop_pc = hook_loop;
            self.boot_stage = BootStage::Faulted;
            self.running = false;
            self.push_log(format!("[HALT] {reason} (step {})", self.total_steps));
        } else if let Err(err) = emu_res {
            let msg = format!("unicorn error @ 0x{cur_pc:08x}: {err:?}");
            self.stop_reason = Some(msg.clone());
            self.boot_stage = BootStage::Faulted;
            self.running = false;
            self.push_log(format!("[FAULT] {msg} (step {})", self.total_steps));
        }

        // Surface new MMIO accesses in the console log
        let recent_snapshot: Vec<MmioAccess> = {
            let mm = self.mmio.borrow();
            let total_seen = mm.recent.len();
            if total_seen > 0 {
                let take_n = (total_seen.saturating_sub(self.last_logged_mmio)).min(4);
                let items = mm.recent[total_seen - take_n..].to_vec();
                self.last_logged_mmio = total_seen;
                items
            } else {
                Vec::new()
            }
        };
        for a in recent_snapshot {
            let op = if a.is_write { "W" } else { "R" };
            self.push_log(format!(
                "[MMIO] {op}{} 0x{:08x} = 0x{:08x} ({})",
                a.size,
                a.addr,
                a.value,
                describe_addr(a.addr)
            ));
        }

        Ok(())
    }

    pub fn set_skip_oobe(&mut self, skip: bool) {
        self.hook_state.borrow_mut().skip_oobe = skip;
    }

    pub fn set_battery_pct(&mut self, pct: u8) {
        self.mmio.borrow_mut().battery_pct = pct.min(100);
    }

    pub fn sensor_snapshot(&self) -> crate::mmio::SensorState {
        self.mmio.borrow().sensors.clone()
    }

    pub fn set_sensors(&mut self, hr_bpm: u8, spo2_pct: u8, steps: u32, temp_c: f32, backlight_pct: u8, motor_on: bool) {
        let mut mm = self.mmio.borrow_mut();
        mm.sensors.hr_bpm = hr_bpm;
        mm.sensors.spo2_pct = spo2_pct.min(100);
        mm.sensors.steps = steps;
        mm.sensors.temp_c = temp_c;
        mm.sensors.backlight_pct = backlight_pct.min(100);
        mm.sensors.motor_on = motor_on;
    }

    pub fn push_gps_gga(&mut self, lat_deg: f64, lon_deg: f64, sats: u8) {
        self.mmio.borrow_mut().sensors.push_nmea_gga(lat_deg, lon_deg, sats);
    }

    pub fn dac_pcm_buffered(&self) -> usize {
        self.mmio.borrow().dac_pcm_ring.len()
    }

    pub fn drain_dac_wav_bytes(&self, sample_rate: u32) -> Vec<u8> {
        self.mmio.borrow_mut().drain_dac_pcm_wav_bytes(sample_rate)
    }

    pub fn stream_dac_pcm_to_writer<W: std::io::Write>(&self, w: &mut W) -> std::io::Result<usize> {
        self.mmio.borrow_mut().stream_dac_pcm_to_writer(w)
    }

    /// Updates the virtual `CST816T` touch state (`I2C_0` @ `0x15`) and raises real hardware
    /// `GPIOB` pin 31 IRQ (`IRQ 37`, `exc 53`), letting unmodified `gpio_acts_isr` -> `0x1008_4c00`
    /// -> async `I2C_0` read -> `0x1012_8899` -> `tp_queue` -> `lv_touch_rb` run natively.
    pub fn trigger_touch_irq(&mut self, x: u16, y: u16, pressed: bool) {
        let mut mm = self.mmio.borrow_mut();
        mm.touch_x = x.min(465);
        mm.touch_y = y.min(465);
        mm.touch_pressed = pressed;
        mm.trigger_gpio_irq(1, 31);
    }

    /// Raises real hardware `GPIOB` pin 29 IRQ (`crown_irq_gpio_callback`) via `IRQ 37` (`exc 53`).
    pub fn trigger_crown_irq(&mut self) {
        self.mmio.borrow_mut().trigger_gpio_irq(1, 29);
    }

    /// Injects a touch event directly into the firmware's `tpkey` ring buffer (`CST816T` decoded format).
    /// Returns `true` if the firmware profile resolved `tp_queue_addr`.
    pub fn inject_touch(&mut self, x: u16, y: u16, pressed: bool) -> bool {
        {
            let mut mm = self.mmio.borrow_mut();
            mm.touch_x = x.min(465);
            mm.touch_y = y.min(465);
            mm.touch_pressed = pressed;
        }
        let Some(base) = self.hook_state.borrow().profile.tp_queue_addr else {
            return false;
        };
        let mut entry = [0u8; 12];
        entry[0..2].copy_from_slice(&x.min(465).to_le_bytes());
        entry[2..4].copy_from_slice(&y.min(465).to_le_bytes());
        entry[4..6].copy_from_slice(&(u16::from(pressed)).to_le_bytes());
        // Write into slot 0, clear last_ts (so elapsed >= 0x9c420), set write_idx=0, count=1.
        let _ = self.uc.mem_write(base, &entry);
        let _ = self.uc.mem_write(base + 0x4c, &0u32.to_le_bytes());
        let _ = self.uc.mem_write(base + 0x54, &[0u8, 1u8, 0u8]);
        true
    }

    /// Returns true when the CPU is parked cleanly at `k_cpu_idle()` (`wfi`, `0xbf30`).
    pub fn is_idle_wfi(&self) -> bool {
        if self.hook_state.borrow().in_handler {
            return false;
        }
        let mut insn = [0u8; 2];
        self.uc.mem_read(self.pc.saturating_sub(2), &mut insn).is_ok()
            && insn == [0x30, 0xbf]
    }

    /// Saves full CPU context, waits until the CPU is parked at idle `wfi` (avoiding LVGL /
    /// `lv_mem_buf_get` re-entrancy crashes mid-frame), and invokes a Thumb-2 firmware function
    /// with `(r0, r1, r2)`, servicing `DE`/`SDMA2`/`LCDC`/`PendSV` until return.
    fn call_thumb_fn(&mut self, fn_addr: u64, r0: u64, r1: u64, r2: u64) -> (bool, u32) {
        // Wait for any in-flight ISR or mid-render frame to reach clean thread idle `wfi`.
        for _ in 0..40 {
            if self.is_idle_wfi() {
                break;
            }
            if self.step_n(25_000).is_err() || self.stop_reason.is_some() {
                break;
            }
        }
        if !self.is_idle_wfi() {
            return (false, 0);
        }
        let regs = [
            RegisterARM::R0,
            RegisterARM::R1,
            RegisterARM::R2,
            RegisterARM::R3,
            RegisterARM::R4,
            RegisterARM::R5,
            RegisterARM::R6,
            RegisterARM::R7,
            RegisterARM::R8,
            RegisterARM::R9,
            RegisterARM::R10,
            RegisterARM::R11,
            RegisterARM::R12,
            RegisterARM::SP,
            RegisterARM::PSP,
            RegisterARM::LR,
            RegisterARM::PC,
            RegisterARM::CPSR,
            RegisterARM::CONTROL,
            RegisterARM::PRIMASK,
            RegisterARM::BASEPRI,
        ];
        let saved: Vec<(RegisterARM, u64)> = regs
            .iter()
            .map(|&r| (r, self.uc.reg_read(r).unwrap_or(0)))
            .collect();
        let (old_steps, old_limit, old_in_handler, old_in_thumb_call, old_pending, old_stop) = {
            let mut st = self.hook_state.borrow_mut();
            let prev = (
                st.burst_steps,
                st.burst_limit,
                st.in_handler,
                st.in_thumb_call,
                st.pending_exception.take(),
                st.stop_reason.take(),
            );
            st.burst_steps = 0;
            st.burst_limit = 120_000_000;
            st.in_handler = false;
            st.in_thumb_call = true;
            prev
        };
        let (old_timer0, old_lcdc) = {
            let mut mm = self.mmio.borrow_mut();
            let prev = (mm.timer0_irq_pending, mm.lcdc_irq_pending);
            mm.timer0_irq_pending = false;
            mm.lcdc_irq_pending = false;
            prev
        };
        let _ = self.uc.reg_write(RegisterARM::R0, r0);
        let _ = self.uc.reg_write(RegisterARM::R1, r1);
        let _ = self.uc.reg_write(RegisterARM::R2, r2);
        // Run synchronous firmware calls on a dedicated 64 KiB scratch stack in PSRAM (below ACPT
        // @ 0x387f_f000) so deep call trees like view_cache_set_focus_view never overflow the
        // interrupted Zephyr thread's stack guard (e.g. ui_service sp_b=0x2ff8_40e8).
        const SCRATCH_SP: u64 = 0x387f_0000;
        let _ = self.uc.reg_write(RegisterARM::SP, SCRATCH_SP);
        let _ = self.uc.reg_write(RegisterARM::PSP, SCRATCH_SP);
        let _ = self.uc.reg_write(RegisterARM::PRIMASK, 0);
        let _ = self.uc.reg_write(RegisterARM::BASEPRI, 0);
        let _ = self.uc.reg_write(RegisterARM::LR, RETURN_SENTINEL | 1);
        let mut cur_pc = fn_addr | 1;
        let mut total_budget = 120_000_000usize;
        let mut exc_iters = 0usize;
        let mut ok = false;
        let aot_hooks: [Option<u64>; 9] = {
            let p = self.hook_state.borrow().profile;
            [
                p.sw_lz4_addr,
                p.sw_memcpy_addr,
                p.k_thread_priority_set_addr,
                p.gui_thread_check_addr,
                p.ble_is_connected_addr,
                p.bind_is_bound_call,
                p.surface_get_draw_buf_hook,
                p.plate_dial_ctx_hook,
                p.res_file_check_ret,
            ]
        };
        let is_hook_pc = |addr: u64| -> bool {
            let a = addr & !1;
            aot_hooks.iter().any(|h| *h == Some(a))
        };
        let prof_aot = std::env::var_os("KRONO_AOT_PROF").is_some();
        let mut aot_steps = 0usize;
        let mut uni_steps = 0usize;
        let mut aot_us = 0u128;
        let mut uni_us = 0u128;
        let mut aot_calls = 0usize;
        let mut uni_calls = 0usize;
        let mut exit_pcs: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
        let s_before = self.hook_state.borrow().total_steps;
        while total_budget > 0 && exc_iters < 40_000 {
            if let Some(ref aot) = self.aot_engine {
                if !self.hook_state.borrow().in_handler
                    && !self.mmio.borrow().any_irq_pending()
                    && !self
                        .bt_engine
                        .borrow()
                        .irq_pending
                        .load(std::sync::atomic::Ordering::Acquire)
                {
                    let _ta = std::time::Instant::now();
                    let mut host_ctx = AotHostCtx {
                        mmio: &self.mmio,
                        gpu: &self.gpu_engine,
                        bt: &self.bt_engine,
                        bus: &self._shared_bus,
                    };
                    self.aot_cpu.host_ctx = &mut host_ctx as *mut AotHostCtx as *mut std::ffi::c_void;
                    aot.sync_from_uc(&self.uc, &mut self.aot_cpu, cur_pc);
                    let mut rc;
                    let mut total_ran = 0usize;
                    let mut in_handler_aot = false;
                    let take_irq_rust = |cpu: &mut crate::recomp::cpu::CpuState,
                                         mmio: &Rc<RefCell<MmioState>>,
                                         gpu: &Rc<RefCell<GpuEngine>>|
                     -> bool {
                        if cpu.primask != 0 || cpu.basepri != 0 || (cpu.control & 2) == 0 {
                            return false;
                        }
                        let exc_num = {
                            let mut mm = mmio.borrow_mut();
                            if mm.pendsv_pending {
                                mm.pendsv_pending = false;
                                Some(14)
                            } else if mm.de_irq_pending {
                                drop(mm);
                                gpu.borrow().wait_idle();
                                mmio.borrow_mut().de_irq_pending = false;
                                Some(65)
                            } else if mm.sdma2_irq_pending {
                                drop(mm);
                                gpu.borrow().wait_idle();
                                mmio.borrow_mut().sdma2_irq_pending = false;
                                Some(55)
                            } else if mm.lcdc_irq_pending {
                                mm.lcdc_irq_pending = false;
                                Some(59)
                            } else {
                                None
                            }
                        };
                        if let Some(exc) = exc_num {
                            let vtor = mmio.borrow().vtor as u32;
                            return cpu.enter_exception_rust(vtor, exc).is_ok();
                        }
                        false
                    };
                    let p = self.hook_state.borrow().profile;
                    let in_thumb = self.hook_state.borrow().in_thumb_call;
                    let sim_pair = self.hook_state.borrow().simulated_pair;
                    loop {
                        let slice = total_budget.saturating_sub(total_ran).min(100_000) as u64;
                        if slice == 0 {
                            rc = crate::recomp::cpu::EXIT_BUDGET;
                            break;
                        }
                        let (r, ran) = aot.run_raw(&mut self.aot_cpu, slice);
                        rc = r;
                        total_ran += ran as usize;
                        aot_calls += 1;
                        if rc == crate::recomp::cpu::EXIT_RETURN {
                            break;
                        }
                        if rc == crate::recomp::cpu::EXIT_BUDGET {
                            if !in_handler_aot
                                && take_irq_rust(&mut self.aot_cpu, &self.mmio, &self.gpu_engine)
                            {
                                in_handler_aot = true;
                                exc_iters += 1;
                                continue;
                            }
                            if self.mmio.borrow().any_irq_pending()
                                || self
                                    .bt_engine
                                    .borrow()
                                    .irq_pending
                                    .load(std::sync::atomic::Ordering::Acquire)
                            {
                                break;
                            }
                            continue;
                        }
                        if rc == crate::recomp::cpu::EXIT_MMIO {
                            if try_emulate_mmio_insn(
                                &mut self.aot_cpu,
                                &self._shared_bus,
                                &self.mmio,
                                &self.gpu_engine,
                                &self.bt_engine,
                            ) {
                                total_ran += 1;
                                if !in_handler_aot
                                    && self.aot_cpu.primask == 0
                                    && self.aot_cpu.basepri == 0
                                {
                                    if take_irq_rust(&mut self.aot_cpu, &self.mmio, &self.gpu_engine)
                                    {
                                        in_handler_aot = true;
                                        exc_iters += 1;
                                        continue;
                                    }
                                    if self.mmio.borrow().any_irq_pending()
                                        || self
                                            .bt_engine
                                            .borrow()
                                            .irq_pending
                                            .load(std::sync::atomic::Ordering::Acquire)
                                    {
                                        break;
                                    }
                                }
                                continue;
                            }
                            break;
                        }
                        if rc == crate::recomp::cpu::EXIT_UNLIFTED_PC {
                            let hpc = (self.aot_cpu.r[15] & !1) as u64;
                            if (hpc & 0xffff_ffe0) == 0xffff_ffe0 {
                                if let Ok(ret_pc) = self.aot_cpu.handle_exc_return_rust(hpc as u32) {
                                    in_handler_aot = false;
                                    exc_iters += 1;
                                    if (ret_pc & !1) == (RETURN_SENTINEL as u32 & !1) {
                                        rc = crate::recomp::cpu::EXIT_RETURN;
                                        break;
                                    }
                                    if take_irq_rust(&mut self.aot_cpu, &self.mmio, &self.gpu_engine)
                                    {
                                        in_handler_aot = true;
                                        exc_iters += 1;
                                        continue;
                                    }
                                    if self.aot_cpu.primask == 0
                                        && self.aot_cpu.basepri == 0
                                        && (self.mmio.borrow().any_irq_pending()
                                            || self
                                                .bt_engine
                                                .borrow()
                                                .irq_pending
                                                .load(std::sync::atomic::Ordering::Acquire))
                                    {
                                        break;
                                    }
                                    continue;
                                }
                            }
                            // Handle hottest exact-address hooks inline without syncing back to Unicorn.
                            if Some(hpc) == p.sw_memcpy_addr {
                                let dst = self.aot_cpu.r[0] as u64;
                                let src = self.aot_cpu.r[1] as u64;
                                let len = self.aot_cpu.r[2] as usize;
                                let overlap = dst < src.saturating_add(len as u64)
                                    && src < dst.saturating_add(len as u64);
                                if !overlap && len > 0 && len <= 4 * 1024 * 1024 && dst != 0 && src != 0 {
                                    let mut buf = vec![0u8; len];
                                    if self._shared_bus.mem_read(src, &mut buf)
                                        && self._shared_bus.mem_write(dst, &buf)
                                    {
                                        self.aot_cpu.r[0] = (dst as u32).wrapping_add(len as u32);
                                        self.aot_cpu.r[15] = self.aot_cpu.r[14] & !1;
                                        total_ran += 1;
                                        continue;
                                    }
                                }
                            } else if Some(hpc) == p.sw_lz4_addr {
                                let src = self.aot_cpu.r[0] as u64;
                                let dst = self.aot_cpu.r[1] as u64;
                                let src_len = self.aot_cpu.r[2] as usize;
                                let dst_cap = self.aot_cpu.r[3] as usize;
                                if src != 0 && dst != 0 && src_len > 0 && dst_cap > 0
                                    && src_len <= 2 * 1024 * 1024 && dst_cap <= 2 * 1024 * 1024
                                {
                                    let mut in_buf = vec![0u8; src_len];
                                    if self._shared_bus.mem_read(src, &mut in_buf) {
                                        if let Some(dec) = crate::rom::lz4_decompress_block(&in_buf, dst_cap) {
                                            if self._shared_bus.mem_write(dst, &dec) {
                                                self.aot_cpu.r[0] = dec.len() as u32;
                                                self.aot_cpu.r[15] = self.aot_cpu.r[14] & !1;
                                                total_ran += 1;
                                                continue;
                                            }
                                        }
                                    }
                                }
                            } else if in_thumb && Some(hpc) == p.gui_thread_check_addr {
                                self.aot_cpu.r[15] = (hpc as u32).wrapping_add(0x14);
                                total_ran += 1;
                                continue;
                            } else if in_thumb
                                && Some(hpc) == p.k_thread_priority_set_addr
                                && (self.aot_cpu.r[1] as i32) == 15
                            {
                                self.aot_cpu.r[15] = (hpc as u32).wrapping_add(0x48);
                                total_ran += 1;
                                continue;
                            } else if sim_pair && Some(hpc) == p.ble_is_connected_addr {
                                self.aot_cpu.r[0] = 1;
                                self.aot_cpu.r[15] = self.aot_cpu.r[14] & !1;
                                total_ran += 1;
                                continue;
                            } else if hpc == crate::rom::ROM_STUB_BASE + 0x40 {
                                // Inline Mask ROM `0x7040` (`strlen`) stub for all callers without Unicorn bounce.
                                let src = self.aot_cpu.r[0] as u64;
                                let mut len = 0u32;
                                let mut b = [0u8; 1];
                                if src != 0 {
                                    for i in 0..4096u64 {
                                        if !self._shared_bus.mem_read(src + i, &mut b) || b[0] == 0 {
                                            break;
                                        }
                                        len += 1;
                                    }
                                }
                                self.aot_cpu.r[0] = len;
                                self.aot_cpu.r[15] = self.aot_cpu.r[14] & !1;
                                total_ran += 1;
                                continue;
                            } else if hpc == crate::rom::ROM_STUB_BASE + 0x34
                                || hpc == crate::rom::ROM_STUB_BASE + 0x70
                            {
                                // Inline Mask ROM `0x7034`/`0x7070` (`memcpy`) stub for all callers without Unicorn bounce.
                                let dst = self.aot_cpu.r[0] as u64;
                                let src = self.aot_cpu.r[1] as u64;
                                let len = (self.aot_cpu.r[2] as usize).min(2 * 1024 * 1024);
                                let copied = if len == 0 {
                                    true
                                } else {
                                    let mut buf = vec![0u8; len];
                                    self._shared_bus.mem_read(src, &mut buf)
                                        && self._shared_bus.mem_write(dst, &buf)
                                };
                                if copied {
                                    self.aot_cpu.r[15] = self.aot_cpu.r[14] & !1;
                                    total_ran += 1;
                                    continue;
                                }
                            } else if p.sw_memcpy_addr.is_some() && hpc == 0x1005_9f46 {
                                // Zephyr `arch_swap` tail right after `str r2, [SCB->ICSR]`:
                                //   0x10059f46: movs r0, #0
                                //   0x10059f48: msr  basepri, r0   (unmasks PendSV right here!)
                                //   0x10059f4c: isb  sy
                                let mut seq = [0u8; 6];
                                if self._shared_bus.mem_read(hpc, &mut seq)
                                    && seq == [0x00, 0x20, 0x80, 0xf3, 0x11, 0x88]
                                {
                                    self.aot_cpu.r[0] = 0;
                                    self.aot_cpu.basepri = 0;
                                    self.aot_cpu.r[15] = 0x1005_9f4c;
                                    total_ran += 2;
                                    if !in_handler_aot
                                        && self.aot_cpu.primask == 0
                                        && self.mmio.borrow().pendsv_pending
                                        && (self.aot_cpu.control & 2) != 0
                                    {
                                        let vtor = self.mmio.borrow().vtor as u32;
                                        self.mmio.borrow_mut().pendsv_pending = false;
                                        if self.aot_cpu.enter_exception_rust(vtor, 14).is_ok() {
                                            in_handler_aot = true;
                                            exc_iters += 1;
                                            continue;
                                        }
                                    }
                                    continue;
                                }
                            }
                        }
                        break;
                    }
                    aot_us += _ta.elapsed().as_micros();
                    self.aot_cpu.host_ctx = std::ptr::null_mut();
                    self.hook_state.borrow_mut().in_handler = in_handler_aot;
                    if total_ran > 0 {
                        aot.sync_to_uc(&mut self.uc, &self.aot_cpu);
                        aot_steps += total_ran;
                        total_budget = total_budget.saturating_sub(total_ran);
                        {
                            let mut st = self.hook_state.borrow_mut();
                            st.burst_steps += total_ran;
                            st.total_steps += total_ran;
                        }
                        cur_pc = (self.aot_cpu.r[15] | 1) as u64;
                        if rc == crate::recomp::cpu::EXIT_RETURN
                            || (cur_pc & !1) == (RETURN_SENTINEL & !1)
                        {
                            ok = true;
                            break;
                        }
                        if rc == crate::recomp::cpu::EXIT_BUDGET
                            || (rc == crate::recomp::cpu::EXIT_MMIO
                                && (self.mmio.borrow().any_irq_pending()
                                    || self
                                        .bt_engine
                                        .borrow()
                                        .irq_pending
                                        .load(std::sync::atomic::Ordering::Acquire)))
                        {
                            if let Some(exc_num) = hooks::take_pending_irq(
                                &mut self.uc,
                                &self.hook_state,
                                &self.mmio,
                                &self.gpu_engine,
                                &self.bt_engine,
                            ) {
                                exc_iters += 1;
                                let vtor = self.mmio.borrow().vtor;
                                if let Ok(handler) = enter_exception(&mut self.uc, vtor, exc_num) {
                                    self.hook_state.borrow_mut().in_handler = true;
                                    cur_pc = handler;
                                    continue;
                                }
                                break;
                            }
                            continue;
                        }
                        if prof_aot && rc == crate::recomp::cpu::EXIT_UNLIFTED_PC && !is_hook_pc(cur_pc) {
                            *exit_pcs.entry(cur_pc & !1).or_insert(0) += 1;
                        }
                        if rc == crate::recomp::cpu::EXIT_MMIO
                            || (rc == crate::recomp::cpu::EXIT_UNLIFTED_PC && is_hook_pc(cur_pc))
                        {
                            let res = self.uc.emu_start(cur_pc | 1, RETURN_SENTINEL, 0, 1);
                            if res.is_err() {
                                self.hook_state.borrow_mut().stop_reason = Some(format!(
                                    "AOT MMIO/fault @ pc=0x{cur_pc:08x} addr=0x{:08x}: {res:?}",
                                    self.aot_cpu.fault_addr
                                ));
                                break;
                            }
                            cur_pc = self.uc.reg_read(RegisterARM::PC).unwrap_or(RETURN_SENTINEL);
                            if (cur_pc & !1) == (RETURN_SENTINEL & !1) {
                                ok = true;
                                break;
                            }
                            continue;
                        }
                    } else if prof_aot && rc == crate::recomp::cpu::EXIT_UNLIFTED_PC && !is_hook_pc(cur_pc) {
                        *exit_pcs.entry(cur_pc & !1).or_insert(0) += 1;
                    }
                }
            }
            let u0 = self.hook_state.borrow().total_steps;
            let _tu = std::time::Instant::now();
            // On hybrid AOT runs, bound Unicorn fallback bursts to 4_000 insns when executing
            // outside lifted code so execution bounces back into native Rust AOT at the next
            // lifted branch/return without paying per-64-insn emu_start restart overhead.
            let uni_limit = if self.aot_engine.is_some() {
                total_budget.min(4_000)
            } else {
                total_budget
            };
            // timeout=0 avoids Unicorn's per-call pthread_create/join watchdog thread;
            // bounded instead by `total_budget` (instruction count) and `exc_iters`.
            let _ = self
                .uc
                .emu_start(cur_pc | 1, RETURN_SENTINEL, 0, uni_limit);
            uni_us += _tu.elapsed().as_micros();
            uni_calls += 1;
            let uni_ran = self.hook_state.borrow().total_steps.saturating_sub(u0);
            uni_steps += uni_ran;
            if self.aot_engine.is_some() {
                total_budget = total_budget.saturating_sub(uni_ran.max(1));
            }
            cur_pc = self.uc.reg_read(RegisterARM::PC).unwrap_or(RETURN_SENTINEL);
            if (cur_pc & !1) == (RETURN_SENTINEL & !1) {
                ok = true;
                break;
            }
            if self.hook_state.borrow().stop_reason.is_some() {
                break;
            }
            let pending_exc = self.hook_state.borrow_mut().pending_exception.take();
            if let Some(exc_num) = pending_exc {
                exc_iters += 1;
                let vtor = self.mmio.borrow().vtor;
                if let Ok(handler) = enter_exception(&mut self.uc, vtor, exc_num) {
                    self.hook_state.borrow_mut().in_handler = true;
                    cur_pc = handler;
                    total_budget = total_budget.saturating_sub(500);
                    continue;
                }
                break;
            }
            if (cur_pc & 0xffff_ffe0) == 0xffff_ffe0 {
                exc_iters += 1;
                let lr_val = self.uc.reg_read(RegisterARM::LR).unwrap_or(cur_pc);
                let exc_ret = if (lr_val & 0xffff_ffe0) == 0xffff_ffe0 { lr_val } else { cur_pc };
                if let Ok(ret_pc) = handle_exc_return(&mut self.uc, exc_ret) {
                    self.hook_state.borrow_mut().in_handler = false;
                    cur_pc = ret_pc;
                    if (cur_pc & !1) == (RETURN_SENTINEL & !1) {
                        ok = true;
                        break;
                    }
                    continue;
                }
                break;
            }
            let mut insn = [0u8; 2];
            let was_wfi = self.uc.mem_read(cur_pc.saturating_sub(2), &mut insn).is_ok()
                && insn == [0x30, 0xbf];
            if was_wfi && !self.hook_state.borrow().in_handler {
                let vtor = {
                    let mut mm = self.mmio.borrow_mut();
                    mm.advance_timer(32_000);
                    mm.regs
                        .entry(0x4000_c100)
                        .and_modify(|v| *v |= 0x4)
                        .or_insert(0x4);
                    mm.vtor
                };
                if let Ok(handler) = enter_exception(&mut self.uc, vtor, 18) {
                    self.hook_state.borrow_mut().in_handler = true;
                    cur_pc = handler;
                    exc_iters += 1;
                    total_budget = total_budget.saturating_sub(50_000);
                    continue;
                }
            }
            if self.aot_engine.is_none() {
                total_budget = total_budget.saturating_sub(50_000);
            }
            if self.hook_state.borrow().burst_steps >= 119_500_000 {
                break;
            }
        }
        let ret = self.uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
        if prof_aot && (aot_steps > 0 || uni_steps > 50_000) {
            let mut top: Vec<_> = exit_pcs.into_iter().collect();
            top.sort_by(|a, b| b.1.cmp(&a.1));
            top.truncate(12);
            let _ = s_before;
            eprintln!(
                "[AOT-PROF] fn=0x{fn_addr:08x} ok={ok} aot={aot_steps} ({:.1}ms/{aot_calls}c) uni={uni_steps} ({:.1}ms/{uni_calls}c) ({:.1}% native) stop={:?} top_exits={:?}",
                aot_us as f64 / 1000.0,
                uni_us as f64 / 1000.0,
                if aot_steps + uni_steps > 0 { aot_steps as f64 / (aot_steps + uni_steps) as f64 * 100.0 } else { 0.0 },
                self.hook_state.borrow().stop_reason,
                top.iter().map(|(k, v)| format!("0x{k:08x}:{v}")).collect::<Vec<_>>()
            );
        }
        {
            let mut st = self.hook_state.borrow_mut();
            st.burst_steps = old_steps;
            st.burst_limit = old_limit;
            st.in_handler = old_in_handler;
            st.in_thumb_call = old_in_thumb_call;
            st.pending_exception = old_pending;
            st.stop_reason = old_stop;
        }
        {
            let mut mm = self.mmio.borrow_mut();
            mm.timer0_irq_pending = old_timer0;
            mm.lcdc_irq_pending = old_lcdc;
        }
        for (r, v) in saved {
            let _ = self.uc.reg_write(r, v);
        }
        (ok, ret)
    }

    /// Saves CPU context and invokes LVGL `task_handler` (`lv_indev_read_all + lv_timer_handler`),
    /// servicing any `DE` / `SDMA2` / `LCDC` hardware IRQs it triggers until it returns.
    pub fn pump_lvgl_task_handler(&mut self) -> bool {
        let Some(fn_addr) = self.hook_state.borrow().profile.lvgl_task_handler_addr else {
            return false;
        };
        let r0 = self.uc.reg_read(RegisterARM::R0).unwrap_or(0);
        let r1 = self.uc.reg_read(RegisterARM::R1).unwrap_or(0);
        let r2 = self.uc.reg_read(RegisterARM::R2).unwrap_or(0);
        self.call_thumb_fn(fn_addr, r0, r1, r2).0
    }

    /// Invokes the firmware's `ui_service` display vsync callback (`0x1007_da10` on v1.0.6),
    /// which steps `view_cache` slide animations, drains `tp_queue` through the gesture manager
    /// (`gesture_begin`/`gesture_move`/`gesture_end`) into `lv_touch_rb`, and posts surface updates.
    pub fn tick_ui_vsync(&mut self) -> bool {
        let Some(fn_addr) = self.hook_state.borrow().profile.ui_vsync_cb_addr else {
            return false;
        };
        self.call_thumb_fn(fn_addr, 0, 0, 0).0
    }

    /// Simulates a FitBeing companion-app pairing completion inside the unmodified firmware:
    /// marks `ble_is_connected()` true (`0x100f_4fbc` hook) and `bindinfo` state (`0x3800_7bfd`)
    /// as bound (`2`), then invokes `bind_event_cb(1)` (`0x1008_e9f8` -> `binding_go_success`
    /// `0x100a_9d38`, pushing `bind_result_view` `0x4f` / 79).
    pub fn simulate_pair(&mut self) -> bool {
        let (cb_opt, state_opt) = {
            let p = self.hook_state.borrow().profile;
            (p.bind_event_cb_addr, p.bind_state_addr)
        };
        let Some(cb_addr) = cb_opt else {
            return false;
        };
        self.hook_state.borrow_mut().simulated_pair = true;
        if let Some(state_addr) = state_opt {
            let _ = self.uc.mem_write(state_addr, &[2u8]);
        }
        self.mmio.borrow_mut().view_surfaces.clear();
        self.call_thumb_fn(cb_addr, 1, 0, 0).0
    }

    /// Completes the `bind_result_view` ("Well Done") transition into `launcher` (`dial_ui`,
    /// view 59) by calling the firmware's `bind_result_done()` (`0x1009_8d28` on v1.0.6).
    pub fn finish_pair(&mut self) -> bool {
        let Some(done_addr) = self.hook_state.borrow().profile.bind_result_done_addr else {
            return false;
        };
        self.mmio.borrow_mut().view_surfaces.clear();
        let ok = self.call_thumb_fn(done_addr, 0, 0, 0).0;
        if ok {
            self.hook_state.borrow_mut().skip_oobe = true;
        }
        ok
    }

    /// Routes a touch sample through the firmware's native `tp_queue` -> `ui_vsync_cb`
    /// (`input_pointer_proc` + gesture manager + `rbuf_put` into `lv_touch_rb`) -> LVGL
    /// `task_handler` path when `ui_vsync_cb_addr` is resolved, so both LVGL widgets and
    /// `view_cache` page swipes (e.g. OOBE Page 1 -> QR Page 2, watchface carousel) work natively.
    /// Falls back to writing directly into `lv_touch_rb` when `ui_vsync_cb_addr` is unavailable.
    pub fn inject_touch_and_pump(&mut self, x: u16, y: u16, pressed: bool) -> bool {
        let _ = self.inject_touch(x, y, pressed);
        let (has_vsync, rb_opt, put_opt, state_opt) = {
            let p = self.hook_state.borrow().profile;
            (
                p.ui_vsync_cb_addr.is_some(),
                p.lv_touch_rb_addr,
                p.rbuf_put_addr,
                p.lv_touch_state_addr,
            )
        };
        if has_vsync {
            let _ = self.tick_ui_vsync();
            return self.pump_lvgl_task_handler();
        }
        let mut data = [0u8; 20];
        data[0..4].copy_from_slice(&(x.min(465) as i32).to_le_bytes());
        data[4..8].copy_from_slice(&(y.min(465) as i32).to_le_bytes());
        data[0x12] = u8::from(pressed);
        if let (Some(rb_addr), Some(put_fn)) = (rb_opt, put_opt) {
            const SCRATCH_DATA: u64 = 0x387f_e000;
            let _ = self.uc.mem_write(SCRATCH_DATA, &data);
            let _ = self.call_thumb_fn(put_fn, rb_addr, SCRATCH_DATA, data.len() as u64);
        } else if let Some(state_addr) = state_opt {
            let _ = self.uc.mem_write(state_addr, &data);
        } else {
            // Custom OS / non-v1.0.6 firmware: deliver purely via real hardware GPIOB31 + I2C0 CST816T IRQ.
            self.trigger_touch_irq(x, y, pressed);
            return true;
        }
        self.pump_lvgl_task_handler()
    }

    /// Pushes a crown encoder event (`enc_diff`, `pressed`) into the firmware's LVGL encoder
    /// ring buffer (`0x3800_18e8` on v1.0.6, derived by `FirmwareProfile`) and pumps LVGL.
    ///
    /// Note: unmodified `v1.0.6` `indev_encoder_proc` (`0x1002_385e`–`0x1002_3878`) zeroes
    /// `enc_diff` unless `pressed == true` (`LV_INDEV_STATE_PRESSED = 1`).
    pub fn inject_crown_and_pump(&mut self, diff: i16, pressed: bool) -> bool {
        let Some(base) = self.hook_state.borrow().profile.lv_crown_rb_addr else {
            // Custom OS / non-v1.0.6 firmware: deliver purely via real hardware encoder GPIO IRQ.
            self.trigger_crown_irq();
            return true;
        };
        let mut hdr = [0u8; 12];
        if self.uc.mem_read(base, &mut hdr).is_err() {
            return false;
        }
        let head = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let mask = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]);
        let eff_mask = if mask == 0 { 0x7 } else { mask };
        let slot_addr = base + ((head & eff_mask) as u64) * 4;
        let mut slot = [0u8; 4];
        slot[0..2].copy_from_slice(&diff.to_le_bytes());
        slot[2] = u8::from(pressed);
        let _ = self.uc.mem_write(slot_addr + 0x14, &slot);
        let _ = self.uc.mem_write(base, &head.wrapping_add(1).to_le_bytes());
        self.pump_lvgl_task_handler()
    }

    /// Handles a physical crown click in `Real FW FB` mode: opens the real App List
    /// (`apps_view` `0x86` or `apps_waterfall_view` `0xd0` with presenter `0x101b_4c44` via
    /// `0x100d_2100`) when toggled from home, or returns home (`view 59` via `0x100f_4510`) otherwise.
    pub fn press_crown_button(&mut self, open_menu: bool) -> bool {
        let (app_opt, home_opt) = {
            let p = self.hook_state.borrow().profile;
            (p.open_app_list_addr, p.go_home_addr)
        };
        if open_menu {
            let Some(app_fn) = app_opt else {
                // Custom OS: deliver real crown button GPIO IRQ (GPIOA pin 10).
                self.mmio.borrow_mut().trigger_gpio_irq(0, 10);
                return true;
            };
            self.mmio.borrow_mut().view_surfaces.clear();
            self.call_thumb_fn(app_fn, 0, 0, 0).0
        } else {
            let Some(home_fn) = home_opt else {
                self.mmio.borrow_mut().trigger_gpio_irq(0, 10);
                return true;
            };
            self.mmio.borrow_mut().view_surfaces.clear();
            self.call_thumb_fn(home_fn, 0, 0, 0).0
        }
    }

    /// Handles a physical second/red side button click in `Real FW FB` mode: opens the real
    /// `sport_list_view` (Workouts, view `0x58` / 88) via `0x100e_0f48`.
    pub fn press_side_button(&mut self) -> bool {
        let Some(workouts_fn) = self.hook_state.borrow().profile.open_workouts_addr else {
            // Custom OS: deliver real side button GPIO IRQ (GPIOA pin 11).
            self.mmio.borrow_mut().trigger_gpio_irq(0, 11);
            return true;
        };
        self.mmio.borrow_mut().view_surfaces.clear();
        self.call_thumb_fn(workouts_fn, 0, 0, 0).0
    }

    /// Reads `(active_idx, view_ids)` from the firmware's live `g_view_cache` / `view_cache_dsc`
    /// carousel state (e.g. `[51, 59, 55, 61, 65, 57, 60]` on v1.0.6).
    pub fn carousel_state(&self) -> Option<(usize, Vec<u16>)> {
        let vc_addr = self.hook_state.borrow().profile.g_view_cache_addr?;
        let mut vc = [0u8; 0x1c];
        self.uc.mem_read(vc_addr, &mut vc).ok()?;
        let dsc_addr = u32::from_le_bytes([vc[0x0c], vc[0x0d], vc[0x0e], vc[0x0f]]) as u64;
        if dsc_addr == 0 {
            return None;
        }
        let mut dsc = [0u8; 8];
        self.uc.mem_read(dsc_addr, &mut dsc).ok()?;
        let count = dsc[2] as usize;
        let list_ptr = u32::from_le_bytes([dsc[4], dsc[5], dsc[6], dsc[7]]) as u64;
        if count == 0 || count > 32 || list_ptr == 0 {
            return None;
        }
        let raw_ids = self.uc.mem_read_as_vec(list_ptr, count * 2).ok()?;
        let ids: Vec<u16> = raw_ids
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let focus_idx = vc[0x15] as usize;
        Some((focus_idx.min(ids.len().saturating_sub(1)), ids))
    }

    /// Calls unmodified firmware's `view_cache_set_focus_view(view_id)` (`0x100e_fd5c` on v1.0.6)
    /// and lets `ui_service` / `display_workq` settle so the real target view renders at `(0, 0)`.
    #[cfg(test)]
    pub fn focus_view(&mut self, view_id: u16) -> bool {
        let Some(fn_addr) = self
            .hook_state
            .borrow()
            .profile
            .view_cache_set_focus_view_addr
        else {
            return false;
        };
        self.mmio.borrow_mut().view_surfaces.clear();
        let _ = self.call_thumb_fn(fn_addr, view_id as u64, 0, 0);
        let w0 = self.idle_wfi_hits;
        for _ in 0..2_000 {
            if self.idle_wfi_hits >= w0 + 100 || self.stop_reason.is_some() {
                break;
            }
            let _ = self.step_n(200_000);
        }
        self.mmio.borrow_mut().psram_fb_seq += 1;
        true
    }

    /// Switches the real firmware carousel left/right by `delta` views relative to the current
    /// focused view in `g_view_cache` (e.g. watchface `59` <-> Activity `55` <-> Suggestions `51`).
    #[cfg(test)]
    pub fn cycle_carousel_view(&mut self, delta: isize) -> Option<u16> {
        let (cur_idx, ids) = self.carousel_state()?;
        if ids.is_empty() {
            return None;
        }
        let len = ids.len() as isize;
        let next_idx = ((cur_idx as isize + delta).rem_euclid(len)) as usize;
        let target = ids[next_idx];
        self.focus_view(target).then_some(target)
    }

    /// Invokes unmodified `plate_dial_tick(ctx, delta_ms)` (`0x100d_9188` on v1.0.6) and pumps
    /// LVGL so the watchface hands, weekday needle, and sub-dials tick live against the host RTC.
    /// Returns the `view_id` (from `ui_view_entry_t + 0x10` in flash) of the topmost focused
    /// full-screen view covering `(0, 0)-(465, 465)`, e.g. `59` (watchface), `67` (notifications),
    /// `134` (`apps_view`), `55` (activity), `51` (suggestions).
    pub fn topmost_view_id(&self) -> Option<u16> {
        let mut best: Option<(u8, u16)> = None;
        let mut entry = [0u8; 0x24];
        let mut id_b = [0u8; 2];
        for &(surf, _) in &self.mmio.borrow().view_surfaces {
            if surf >= 0x40 && self.uc.mem_read(surf - 0x40, &mut entry).is_ok() {
                let ep = u32::from_le_bytes([entry[0x14], entry[0x15], entry[0x16], entry[0x17]]);
                if !(0x1000_0000..0x1020_0000).contains(&ep) {
                    continue;
                }
                let x1 = i16::from_le_bytes([entry[0x18], entry[0x19]]);
                let y1 = i16::from_le_bytes([entry[0x1a], entry[0x1b]]);
                let x2 = i16::from_le_bytes([entry[0x1c], entry[0x1d]]);
                let y2 = i16::from_le_bytes([entry[0x1e], entry[0x1f]]);
                if x1 == 0 && y1 == 0 && x2 == 465 && y2 == 465 {
                    let focus = entry[0x22];
                    if self.uc.mem_read(ep as u64 + 0x10, &mut id_b).is_ok() {
                        let vid = u16::from_le_bytes(id_b);
                        if best.map(|(bf, _)| focus >= bf).unwrap_or(true) {
                            best = Some((focus, vid));
                        }
                    }
                }
            }
        }
        best.map(|(_, vid)| vid)
    }

    pub fn tick_watchface(&mut self, delta_ms: u32) -> bool {
        let Some(tick_fn) = self.hook_state.borrow().profile.plate_dial_tick_addr else {
            return false;
        };
        let Some(ctx) = self.mmio.borrow().plate_dial_ctx else {
            return false;
        };
        // Only tick when watchface view 59 is actually topmost (skips off-screen notifications,
        // menus, and non-59 carousel neighbors — preventing 250-780ms stalls!).
        if let Some(top_vid) = self.topmost_view_id() {
            if top_vid != 59 {
                return false;
            }
        } else if let Some((idx, ids)) = self.carousel_state() {
            if ids.get(idx).copied() != Some(59) {
                return false;
            }
        }
        // Sync the firmware's software-cached rtc_time_t (`*(*(rtc_cache_holder + 0x1c))`)
        // from our emulated RTC (rtc_override or live host local clock) before ticking widgets.
        if let Some(holder) = self.hook_state.borrow().profile.rtc_cache_holder_addr {
            let mut ptr_b = [0u8; 4];
            if self.uc.mem_read(holder + 0x1c, &mut ptr_b).is_ok() {
                let rtc_ptr = u32::from_le_bytes(ptr_b) as u64;
                if (0x3800_0000..0x3880_0000).contains(&rtc_ptr) || (0x2ff0_0000..0x3010_0000).contains(&rtc_ptr) {
                    use chrono::{Datelike, Local, Timelike};
                    let now = self
                        .mmio
                        .borrow()
                        .rtc_override
                        .unwrap_or_else(|| Local::now().naive_local());
                    let mut buf = [0u8; 8];
                    buf[0..2].copy_from_slice(&(now.year() as u16).to_le_bytes());
                    buf[2] = now.month() as u8;
                    buf[3] = now.day() as u8;
                    buf[4] = now.hour() as u8;
                    buf[5] = now.minute() as u8;
                    buf[6] = now.second() as u8;
                    buf[7] = now.weekday().num_days_from_monday() as u8;
                    let _ = self.uc.mem_write(rtc_ptr, &buf);
                }
            }
        }
        let (ok, _) = self.call_thumb_fn(tick_fn, ctx, delta_ms as u64, 0);
        let _ = self.pump_lvgl_task_handler();
        self.mmio.borrow_mut().psram_fb_seq += 1;
        ok
    }

    pub fn clear_stall(&mut self) {
        self.stop_reason = None;
        self.loop_pc = None;
        self.hook_state.borrow_mut().pc_hits.clear();
    }

    pub fn set_mmio_override(&mut self, addr: u64, val: u64) {
        self.mmio.borrow_mut().overrides.insert(addr, val);
        // Clear any polling-loop halt so the user can resume execution with the new override
        self.clear_stall();
        self.push_log(format!(
            "[MMIO] Override set: 0x{addr:08x} -> 0x{val:08x} ({})",
            describe_addr(addr)
        ));
    }

    pub fn reset(&mut self) -> Result<()> {
        let ota = self.ota.clone();
        let nor_path = self.nor_backing_path.clone();
        let _ = self.save_nor();
        *self = Self::new_with_nor(ota, nor_path)?;
        Ok(())
    }

    pub fn regs(&self) -> [u32; 16] {
        let ids = [
            RegisterARM::R0,
            RegisterARM::R1,
            RegisterARM::R2,
            RegisterARM::R3,
            RegisterARM::R4,
            RegisterARM::R5,
            RegisterARM::R6,
            RegisterARM::R7,
            RegisterARM::R8,
            RegisterARM::R9,
            RegisterARM::R10,
            RegisterARM::R11,
            RegisterARM::R12,
            RegisterARM::SP,
            RegisterARM::LR,
            RegisterARM::PC,
        ];
        let mut out = [0u32; 16];
        for (i, id) in ids.iter().enumerate() {
            out[i] = self.uc.reg_read(*id).unwrap_or(0) as u32;
        }
        out
    }

    pub fn top_reads(&self, n: usize) -> Vec<(u64, usize)> {
        self.mmio.borrow().top_reads(n)
    }

    pub fn top_writes(&self, n: usize) -> Vec<(u64, usize)> {
        self.mmio.borrow().top_writes(n)
    }

    pub fn recent_mmio(&self, n: usize) -> Vec<MmioAccess> {
        self.mmio
            .borrow()
            .recent
            .iter()
            .rev()
            .take(n)
            .cloned()
            .rev()
            .collect()
    }

    pub fn overrides(&self) -> Vec<(u64, u64)> {
        let mut items: Vec<(u64, u64)> = self
            .mmio
            .borrow()
            .overrides
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        items.sort_by_key(|(k, _)| *k);
        items
    }

    pub fn total_mmio_ops(&self) -> usize {
        let mm = self.mmio.borrow();
        mm.read_counts.values().sum::<usize>() + mm.write_counts.values().sum::<usize>()
    }

    /// Total estimated instructions executed including synchronous `call_thumb_fn` calls.
    pub fn is_custom_os(&self) -> bool {
        self.hook_state.borrow().profile.sw_memcpy_addr.is_none()
    }

    pub fn hook_total_steps(&self) -> usize {
        self.hook_state.borrow().total_steps
    }

    /// Live parallel hardware engine telemetry:
    /// `(gpu_jobs_completed, bt_mailbox_acks, bt_ready, bt_adv, bt_scan, bt_adv_bytes, bt_rsp_bytes)`.
    pub fn engine_stats(&self) -> (u64, u64, bool, bool, bool, usize, usize) {
        use std::sync::atomic::Ordering;
        let gpu = self.gpu_engine.borrow().jobs_completed.load(Ordering::Relaxed);
        let bt = self.bt_engine.borrow();
        let (scan, adv_n, rsp_n) = bt.adv_summary();
        (
            gpu,
            bt.mailbox_acks.load(Ordering::Relaxed),
            bt.ready.load(Ordering::Relaxed),
            bt.adv_enabled.load(Ordering::Relaxed),
            scan,
            adv_n,
            rsp_n,
        )
    }

    pub fn fb_info(&self) -> (Option<u64>, usize) {
        let mm = self.mmio.borrow();
        if let Some(psram_fb) = mm.psram_fb_addr {
            (Some(psram_fb), mm.psram_fb_seq)
        } else {
            (mm.fb_addr, mm.fb_frame_count)
        }
    }

    /// Lightweight signature of the tracked `view_cache` surface rects/focus bytes so the UI
    /// refreshes `fb_texture` during live slide animations even when `psram_fb_seq` stays flat.
    pub fn view_surface_signature(&self) -> u64 {
        let surfs = self.mmio.borrow().view_surfaces.clone();
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mix = |acc: &mut u64, v: u64| {
            *acc ^= v;
            *acc = acc.wrapping_mul(0x0000_0100_0000_01b3);
        };
        mix(&mut h, surfs.len() as u64);
        let mut entry = [0u8; 0x24];
        for (surf, data) in surfs {
            mix(&mut h, data);
            if surf >= 0x40 && self.uc.mem_read(surf - 0x40, &mut entry).is_ok() {
                mix(&mut h, u64::from_le_bytes(entry[0x18..0x20].try_into().unwrap()));
                mix(&mut h, entry[0x22] as u64);
            }
        }
        h
    }

    pub fn read_framebuffer_rgba(&self, width: usize, height: usize) -> Option<Vec<u8>> {
        // Hardware completion fence: wait for any in-flight krono-gpu-de blits/copies.
        self.gpu_engine.borrow().wait_idle();
        // Prefer real view_cache surface compositing so offscreen preloads (e.g. view 51/55 at
        // x=+/-466) never overwrite the active view (e.g. view 59 watchface at x=0) in the UI,
        // and horizontal/vertical slides composite smoothly just like the real AMOLED panel.
        let (composited, fb_addr) = {
            let mm = self.mmio.borrow();
            (
                composite_view_surfaces_rgba(&self.uc, &mm, width, height),
                mm.psram_fb_addr.or(mm.fb_addr),
            )
        };
        if let Some(rgba) = composited {
            return Some(rgba);
        }
        let raw = self.uc.mem_read_as_vec(fb_addr?, width * height * 2).ok()?;
        if !raw.iter().any(|&b| b != 0) {
            return None;
        }
        Some(decode_rgb565_to_rgba(&raw, width, height))
    }
}

impl Drop for EmulatorSession {
    fn drop(&mut self) {
        let _ = self.save_nor();
    }
}


#[cfg(test)]
mod tests;
