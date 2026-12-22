use crate::flash::{NorFlashImage, Slot, VirtualFlash, NOR_FW0_SYS_OFFSET};
use crate::mmio::{describe_addr, MmioAccess, MmioState};
use crate::ota::{OtaImage, FLASH_BASE, SRAM_BASE, VTOR_ADDR};
use crate::rom::{
    handle_rom_stub, handle_spinor_stub, install_virtual_rom, ROM_STUB_BASE, ROM_STUB_END,
    SPINOR_STUB_BASE, SPINOR_STUB_END,
};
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
const RETURN_SENTINEL: u64 = 0x103f_fffe;
const MMIO_POLL_THRESHOLD: usize = 5_000;
const CPU_SPIN_THRESHOLD: usize = 500_000;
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
struct PcTracker {
    last_step: usize,
    streak: usize,
    mmio_reads_in_streak: usize,
    last_mmio_reads: usize,
}

#[derive(Default)]
struct HookState {
    burst_steps: usize,
    total_steps: usize,
    burst_limit: usize,
    hard_fault_pc: Option<u64>,
    pc_hits: HashMap<u64, PcTracker>,
    stop_reason: Option<String>,
    loop_pc: Option<(u64, usize)>,
    rom_calls: Vec<String>,
    recent_pcs: [u64; 8],
    recent_pc_idx: usize,
    in_handler: bool,
    display_ready: bool,
    bt_cpu_ready: bool,
    bt_msg_injected: bool,
    skip_oobe: bool,
    pending_exception: Option<u32>,
}

fn in_it_block(uc: &Unicorn<()>) -> bool {
    let cpsr = uc.reg_read(RegisterARM::CPSR).unwrap_or(0) as u32;
    let it_state = ((cpsr >> 10) & 0x3f) | (((cpsr >> 25) & 0x3) << 6);
    it_state != 0
}

fn enter_exception(uc: &mut Unicorn<()>, vtor: u64, exc_num: u32) -> Result<u64> {
    let control = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
    let use_psp = (control & 2) != 0;
    let raw_sp = if use_psp {
        uc.reg_read(RegisterARM::PSP).unwrap_or(0)
    } else {
        uc.reg_read(RegisterARM::MSP).unwrap_or(0)
    };
    let frame_sp = if raw_sp != 0 {
        raw_sp
    } else {
        uc.reg_read(RegisterARM::SP).unwrap_or(0)
    };
    let align_pad = (frame_sp & 4) != 0;
    let new_sp = (frame_sp.saturating_sub(32)) & !7;

    let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
    let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
    let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
    let r3 = uc.reg_read(RegisterARM::R3).unwrap_or(0) as u32;
    let r12 = uc.reg_read(RegisterARM::R12).unwrap_or(0) as u32;
    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;
    let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0) as u32;
    let xpsr = (uc.reg_read(RegisterARM::CPSR).unwrap_or(0x0100_0000) as u32)
        | 0x0100_0000
        | if align_pad { 1 << 9 } else { 0 };

    let mut frame = [0u8; 32];
    for (i, w) in [r0, r1, r2, r3, r12, lr, pc & !1, xpsr].iter().enumerate() {
        frame[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    uc.mem_write(new_sp, &frame)
        .map_err(|e| anyhow!("exception stack write @ 0x{new_sp:08x} failed: {e:?}"))?;

    if use_psp {
        uc.reg_write(RegisterARM::PSP, new_sp)
            .map_err(|e| anyhow!("reg_write PSP failed: {e:?}"))?;
    } else {
        uc.reg_write(RegisterARM::MSP, new_sp)
            .map_err(|e| anyhow!("reg_write MSP failed: {e:?}"))?;
    }
    uc.reg_write(RegisterARM::CONTROL, control & !2)
        .map_err(|e| anyhow!("reg_write CONTROL failed: {e:?}"))?;
    let handler_sp = if use_psp {
        let msp = uc.reg_read(RegisterARM::MSP).unwrap_or(0);
        if msp != 0 { msp } else { 0x2ff7_88b0 }
    } else {
        new_sp
    };
    uc.reg_write(RegisterARM::SP, handler_sp)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, if use_psp { 0xffff_fffd } else { 0xffff_fff9 })
        .map_err(|e| anyhow!("reg_write EXC_RETURN LR failed: {e:?}"))?;
    let _ = uc.reg_write(RegisterARM::IPSR, exc_num as u64);

    let mut vec_bytes = [0u8; 4];
    uc.mem_read(vtor + (exc_num as u64) * 4, &mut vec_bytes)
        .map_err(|e| anyhow!("read vector table @ 0x{:08x} failed: {e:?}", vtor + (exc_num as u64) * 4))?;
    let mut handler = u32::from_le_bytes(vec_bytes) as u64;
    if handler == 0 && vtor != VTOR_ADDR {
        uc.mem_read(VTOR_ADDR + (exc_num as u64) * 4, &mut vec_bytes)
            .map_err(|e| anyhow!("read fallback vector table @ 0x{:08x} failed: {e:?}", VTOR_ADDR + (exc_num as u64) * 4))?;
        handler = u32::from_le_bytes(vec_bytes) as u64;
    }
    Ok(handler)
}

fn handle_exc_return(uc: &mut Unicorn<()>, exc_ret: u64) -> Result<u64> {
    let use_psp = (exc_ret & 4) != 0;
    let has_fp = (exc_ret & 0x10) == 0;
    let frame_sp = if use_psp {
        uc.reg_read(RegisterARM::PSP).unwrap_or(0)
    } else {
        uc.reg_read(RegisterARM::MSP).unwrap_or(0)
    };

    let mut frame = [0u8; 32];
    uc.mem_read(frame_sp, &mut frame)
        .map_err(|e| anyhow!("exception unstack read @ 0x{frame_sp:08x} failed: {e:?}"))?;
    let w = |i: usize| u32::from_le_bytes(frame[i * 4..i * 4 + 4].try_into().unwrap());
    let (r0, r1, r2, r3, r12, lr, ret_pc, xpsr) = (w(0), w(1), w(2), w(3), w(4), w(5), w(6), w(7));

    let popped_sp =
        frame_sp + if has_fp { 104 } else { 32 } + if (xpsr & (1 << 9)) != 0 { 4 } else { 0 };
    uc.reg_write(RegisterARM::R0, r0 as u64)
        .map_err(|e| anyhow!("reg_write R0 failed: {e:?}"))?;
    uc.reg_write(RegisterARM::R1, r1 as u64)
        .map_err(|e| anyhow!("reg_write R1 failed: {e:?}"))?;
    uc.reg_write(RegisterARM::R2, r2 as u64)
        .map_err(|e| anyhow!("reg_write R2 failed: {e:?}"))?;
    uc.reg_write(RegisterARM::R3, r3 as u64)
        .map_err(|e| anyhow!("reg_write R3 failed: {e:?}"))?;
    uc.reg_write(RegisterARM::R12, r12 as u64)
        .map_err(|e| anyhow!("reg_write R12 failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, lr as u64)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;
    let cur_cpsr = uc.reg_read(RegisterARM::CPSR).unwrap_or(0x0100_0000) as u32;
    let flag_mask: u32 = 0xf800_0000 | 0x0600_fc00 | 0x000f_0000;
    let restored_cpsr = (cur_cpsr & !flag_mask) | (xpsr & flag_mask) | 0x0100_0000;
    let _ = uc.reg_write(RegisterARM::CPSR, restored_cpsr as u64);
    let _ = uc.reg_write(RegisterARM::IPSR, 0);

    if use_psp {
        uc.reg_write(RegisterARM::PSP, popped_sp)
            .map_err(|e| anyhow!("reg_write PSP failed: {e:?}"))?;
    } else {
        uc.reg_write(RegisterARM::MSP, popped_sp)
            .map_err(|e| anyhow!("reg_write MSP failed: {e:?}"))?;
    }
    let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
    uc.reg_write(RegisterARM::CONTROL, if use_psp { ctrl | 2 } else { ctrl & !2 })
        .map_err(|e| anyhow!("reg_write CONTROL failed: {e:?}"))?;
    uc.reg_write(RegisterARM::SP, popped_sp)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    Ok(ret_pc as u64)
}

fn setup_unicorn(
    ota: &OtaImage,
) -> Result<(
    Unicorn<'static, ()>,
    Rc<RefCell<MmioState>>,
    Rc<RefCell<Option<NorFlashImage>>>,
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

    uc.mem_map(SRAM_BASE, SRAM_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map SRAM failed: {e:?}"))?;
    uc.mem_map(PSRAM_UNCACHED_BASE, PSRAM_UNCACHED_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map uncached PSRAM failed: {e:?}"))?;
    uc.mem_map(PSRAM_BASE, PSRAM_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map PSRAM failed: {e:?}"))?;
    uc.mem_map(0x3100_0000, 64 * 1024, Prot::ALL)
        .map_err(|e| anyhow!("mem_map trace SRAM failed: {e:?}"))?;

    let mmio = Rc::new(RefCell::new(MmioState::new()));

    // Actions MMIO 0x4000_0000..0x4010_0000
    let m_r = Rc::clone(&mmio);
    let m_w = Rc::clone(&mmio);
    uc.mmio_map(
        MMIO_BASE,
        MMIO_SIZE,
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize| -> u64 {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            m_r.borrow_mut().read(pc, MMIO_BASE + offset, size)
        }),
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize, value: u64| {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            m_w.borrow_mut().write(pc, MMIO_BASE + offset, size, value);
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

    let nor = Rc::new(RefCell::new(NorFlashImage::load_default(ota)));
    if let Some(ref img) = *nor.borrow() {
        // Map full 16 MiB SPI NOR XIP window at 0x1200_0000..0x1300_0000 (slot=7 mapping).
        uc.mem_map(NOR_XIP_BASE, NOR_XIP_SIZE, Prot::READ | Prot::WRITE)
            .map_err(|e| anyhow!("mem_map NOR XIP failed: {e:?}"))?;
        uc.mem_write(NOR_XIP_BASE, &img.data)
            .map_err(|e| anyhow!("mem_write NOR XIP failed: {e:?}"))?;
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

    Ok((uc, mmio, nor))
}

fn dma_to_cpu_addr(addr: u32) -> u64 {
    // Inverse of firmware's 0x100ddbf0 SDMA bus alias translation (+0x0400_0000).
    let a = if (0x1400_0000..0x1800_0000).contains(&addr)
        || (0x3c00_0000..0x4000_0000).contains(&addr)
    {
        addr - 0x0400_0000
    } else {
        addr
    };
    a as u64
}

fn execute_sdma2(uc: &mut Unicorn<()>, mm: &MmioState, ctl: u32, dst: u32, src: u32, len: u32) {
    let dst_cpu = dma_to_cpu_addr(dst);
    let src_cpu = dma_to_cpu_addr(src);
    let n = (len as usize).min(2 * 1024 * 1024);
    if dst_cpu == 0 || n == 0 {
        return;
    }
    if (ctl & 0x0100_0000) == 0 && src != 0 {
        // Memory-to-memory copy (src may be SDMA-aliased PSRAM/NOR).
        if let Ok(buf) = uc.mem_read_as_vec(src_cpu, n) {
            let _ = uc.mem_write(dst_cpu, &buf);
        }
    } else if (ctl & 0x0100_0000) != 0 {
        // Solid fill using color registers written at 0x4007_8d00..0x4007_8d08.
        let c0 = mm.regs.get(&0x4007_8d00).copied().unwrap_or(0) as u32;
        let fill = vec![(c0 & 0xff) as u8; n];
        let _ = uc.mem_write(dst_cpu, &fill);
    }
}

fn composite_de_frame(
    uc: &mut Unicorn<()>,
    mm: &MmioState,
    wb_addr: u64,
    wb_stride: u32,
    fill_pos: u32,
    fill_size: u32,
    fill_color: u32,
    ctl: u32,
) {
    let stride = if wb_stride == 0 { 466 * 2 } else { wb_stride as usize };
    let fw = (fill_size & 0xffff) as usize + 1;
    let fh = ((fill_size >> 16) & 0xffff) as usize + 1;
    let fx = (fill_pos & 0xffff) as usize;
    let fy = ((fill_pos >> 16) & 0xffff) as usize;
    // DE_CTL bit 5 (0x20) = color fill enable (confirmed at 0x101f6f54 / 0x101f727c).
    // On ATS3085S DE, color_fill_pos/size X width is in 32-bit (2x RGB565) word units:
    // e.g. 0x009a_00e8 -> (0xe8 + 1) * 4 = 932 bytes = 466 RGB565 pixels (wb_stride = 0x3a4).
    // fill_color is packed RGB565 pair (e.g. 0x1082_1082 = #101010); 0x0000_0000 clears to black.
    if (ctl & (1 << 5)) != 0 && fill_size != 0 && fw * 2 <= 466 && fh <= 466 {
        let px_word = fill_color.to_le_bytes();
        let mut row = vec![0u8; fw * 4];
        for c in row.chunks_exact_mut(4) {
            c.copy_from_slice(&px_word);
        }
        for y in 0..fh {
            let addr = wb_addr + ((fy + y) * stride + fx * 4) as u64;
            let _ = uc.mem_write(addr, &row);
        }
    }
    // DE_CTL bits 25/26/27 (0x02/0x04/0x08 << 24) = l0/l1/l2 enable.
    // Also handle single-layer direct blit mode (ctl & 0x0e00_0000 == 0, ctl & 0x20 == 0, rt_ctl == 0x80)
    // where l2 holds a direct source image (e.g. 40x40 RGB565 icon in language_view).
    let direct_l2 = (ctl & 0x0e00_0000) == 0 && (ctl & (1 << 5)) == 0;
    for (en_bit, base) in [
        (1u32 << 25, 0x4006_c100u64),
        (1u32 << 26, 0x4006_c200u64),
        (1u32 << 27, 0x4006_c700u64),
    ] {
        if (ctl & en_bit) == 0 && !(direct_l2 && base == 0x4006_c700) {
            continue;
        }
        let l_raw = mm.regs.get(&(base + 0x08)).copied().unwrap_or(0) as u32;
        let l_size = mm.regs.get(&(base + 0x04)).copied().unwrap_or(0) as u32;
        if l_raw == 0 || l_size == 0 {
            continue;
        }
        let l_addr = dma_to_cpu_addr(l_raw);
        let l_pos = mm.regs.get(&(base + 0x00)).copied().unwrap_or(0) as u32;
        let l_stride = mm.regs.get(&(base + 0x0c)).copied().unwrap_or(0) as usize;
        let l_len = mm.regs.get(&(base + 0x10)).copied().unwrap_or(0) as usize;
        let l_def = mm.regs.get(&(base + 0x1c)).copied().unwrap_or(0) as u32;
        let lx = (l_pos & 0xffff) as usize;
        let ly = ((l_pos >> 16) & 0xffff) as usize;
        let lw = (l_size & 0xffff) as usize + 1;
        let lh = ((l_size >> 16) & 0xffff) as usize + 1;
        if lw == 0 || lh == 0 || lw > 466 || lh > 466 {
            continue;
        }
        // When a layer points directly at the writeback destination buffer, it is the
        // background operand for blending the next layer on top — do not re-interpret it.
        if l_addr == wb_addr {
            continue;
        }
        let px_count = lw * lh;
        let dr_def = ((l_def >> 16) & 0xff) as u32;
        let dg_def = ((l_def >> 8) & 0xff) as u32;
        let db_def = (l_def & 0xff) as u32;
        let def_565 = (((dr_def >> 3) << 11) | ((dg_def >> 2) << 5) | (db_def >> 3)) as u16;
        let copy_bytes = (lw * 2).min(stride);

        let blend_565 = |dst_p: u16, sr: u32, sg: u32, sb: u32, a: u32| -> u16 {
            if a == 0 {
                return dst_p;
            }
            if a == 255 {
                return ((sr << 11) | (sg << 5) | sb) as u16;
            }
            let dr = ((dst_p >> 11) & 0x1f) as u32;
            let dg = ((dst_p >> 5) & 0x3f) as u32;
            let db = (dst_p & 0x1f) as u32;
            let inv = 255 - a;
            let rr = (sr * a + dr * inv) / 255;
            let rg = (sg * a + dg * inv) / 255;
            let rb = (sb * a + db * inv) / 255;
            ((rr << 11) | (rg << 5) | rb) as u16
        };

        let is_a1 = l_len > 0 && l_len <= (px_count + 7) / 8 + 1 && l_stride <= (lw + 7) / 8;
        let is_a8 = !is_a1 && ((l_len == px_count) || (l_stride == lw && l_def != 0));

        if is_a1 {
            // Packed 1-bit MSB-first font glyph mask tinted with l_def_color (0x00RRGGBB).
            let bit_len = (px_count + 7) / 8;
            if let Ok(bits) = uc.mem_read_as_vec(l_addr, bit_len) {
                let sr = dr_def >> 3;
                let sg = dg_def >> 2;
                let sb = db_def >> 3;
                for y in 0..lh {
                    let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                    let mut dst_row = uc
                        .mem_read_as_vec(dst_addr, copy_bytes)
                        .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                    for x in 0..lw.min(copy_bytes / 2) {
                        let bi = y * lw + x;
                        let set = ((bits[bi >> 3] >> (7 - (bi & 7))) & 1) != 0;
                        if set {
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&def_565.to_le_bytes());
                            let _ = (sr, sg, sb);
                        }
                    }
                    let _ = uc.mem_write(dst_addr, &dst_row);
                }
            }
        } else if is_a8 {
            // 8-bit alpha mask tinted with l_def_color (0x00RRGGBB).
            let sr = dr_def >> 3;
            let sg = dg_def >> 2;
            let sb = db_def >> 3;
            let row_str = if l_stride == 0 { lw } else { l_stride };
            for y in 0..lh {
                if let Ok(src_row) = uc.mem_read_as_vec(l_addr + (y * row_str) as u64, lw) {
                    let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                    let mut dst_row = uc
                        .mem_read_as_vec(dst_addr, copy_bytes)
                        .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                    for x in 0..lw.min(copy_bytes / 2) {
                        let a = src_row[x] as u32;
                        if a == 0 {
                            continue;
                        }
                        let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                        let out_p = blend_565(d, sr, sg, sb, a);
                        dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                    }
                    let _ = uc.mem_write(dst_addr, &dst_row);
                }
            }
        } else if l_stride > 0 {
            let bpp = if l_stride >= lw * 4 {
                4
            } else if l_stride >= lw * 3 {
                3
            } else {
                2
            };
            for y in 0..lh {
                if let Ok(src_row) = uc.mem_read_as_vec(l_addr + (y * l_stride) as u64, lw * bpp) {
                    let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                    if bpp == 2 {
                        let _ = uc.mem_write(dst_addr, &src_row[..copy_bytes.min(src_row.len())]);
                    } else if bpp == 3 {
                        // ARGB8565: RGB565 LE + A8 at [x*3 + 2]
                        let mut dst_row = uc
                            .mem_read_as_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let p = u16::from_le_bytes([src_row[x * 3], src_row[x * 3 + 1]]);
                            let a = src_row[x * 3 + 2] as u32;
                            if a == 0 {
                                continue;
                            }
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(
                                d,
                                ((p >> 11) & 0x1f) as u32,
                                ((p >> 5) & 0x3f) as u32,
                                (p & 0x1f) as u32,
                                a,
                            );
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.mem_write(dst_addr, &dst_row);
                    } else {
                        let mut dst_row = uc
                            .mem_read_as_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let b = (src_row[x * 4] as u32) >> 3;
                            let g = (src_row[x * 4 + 1] as u32) >> 2;
                            let r = (src_row[x * 4 + 2] as u32) >> 3;
                            let a = src_row[x * 4 + 3] as u32;
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(d, r, g, b, a);
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.mem_write(dst_addr, &dst_row);
                    }
                }
            }
        }
    }
}

fn attach_code_hook(
    uc: &mut Unicorn<'static, ()>,
    state: Rc<RefCell<HookState>>,
    mmio: Rc<RefCell<MmioState>>,
    nor: Rc<RefCell<Option<NorFlashImage>>>,
) -> Result<()> {
    uc.add_code_hook(0, u64::MAX, move |uc, addr, _size| {
        if addr == 0x1009_a522 && state.borrow().skip_oobe {
            // Simulate a paired watch (bindinfo state == 2) so binding_view_init
            // still runs its setup callbacks and launcher opens dial_ui (view 59) instead of OOBE.
            let _ = uc.mem_write(0x3800_7bfd, &[2u8]);
        }
        if addr == 0x1005_646c || addr == 0x1005_6480 {
            // I2C sensor bus wrappers (no physical sensors attached): return 0 so drivers
            // don't trip the 10-error watchdog reboot in 0x1002_4e50.
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            let _ = uc.reg_write(RegisterARM::R0, 0);
            let _ = uc.reg_write(RegisterARM::PC, lr | 1);
            return;
        }
        if addr == 0x100d_c6ca {
            let _ = uc.reg_write(RegisterARM::PC, 0x100d_c6cf);
            let mut st = state.borrow_mut();
            st.bt_cpu_ready = true;
            st.rom_calls.push(String::from("[EMU] Simulated BT CPU ready (skipped IPC sem)"));
            return;
        }
        if addr == 0x1000_2646 {
            let inject = {
                let mut st = state.borrow_mut();
                if st.bt_cpu_ready && !st.bt_msg_injected && mmio.borrow().psram_fb_seq >= 4 {
                    st.bt_msg_injected = true;
                    st.rom_calls.push(String::from("[EMU] Injected MSG_BT_ENGINE_READY (0x1d) -> start launcher"));
                    true
                } else {
                    false
                }
            };
            if inject {
                let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
                // msg.type = 0x1d (MSG_BT_ENGINE_READY) at [sp + 0x0a]
                let _ = uc.mem_write(sp + 0x0a, &[0x1du8]);
                let _ = uc.reg_write(RegisterARM::R0, 1);
                let _ = uc.reg_write(RegisterARM::PC, 0x1000_2659);
                return;
            }
        }
        if addr == 0x100f_7524 && nor.borrow().is_none() {
            let _ = uc.reg_write(RegisterARM::R0, 0);
            let mut st = state.borrow_mut();
            st.rom_calls.push(String::from("[EMU] Overrode _res_file_check() return -> 0"));
        }
        if (ROM_STUB_BASE..ROM_STUB_END).contains(&addr) && (addr - ROM_STUB_BASE) % 4 == 0 {
            if let Some(msg) = handle_rom_stub(uc, addr) {
                state.borrow_mut().rom_calls.push(msg);
            }
        } else if (SPINOR_STUB_BASE..SPINOR_STUB_END).contains(&addr)
            && (addr - SPINOR_STUB_BASE) % 4 == 0
        {
            let mut nor_ref = nor.borrow_mut();
            if let Some(msg) = handle_spinor_stub(uc, addr, nor_ref.as_mut()) {
                state.borrow_mut().rom_calls.push(msg);
            }
        }

        let mut st = state.borrow_mut();
        st.burst_steps += 1;
        st.total_steps += 1;
        let total_steps = st.total_steps;
        let idx = st.recent_pc_idx;
        st.recent_pcs[idx] = addr;
        st.recent_pc_idx = (idx + 1) & 7;

        if let Some(hf) = st.hard_fault_pc {
            if addr == hf {
                st.stop_reason = Some(format!("hit HardFault handler @ 0x{addr:08x}"));
                let _ = uc.emu_stop();
                return;
            }
        }

        let (cur_mmio_reads, last_is_timer) = {
            let mm = mmio.borrow();
            let is_timer = mm
                .recent
                .last()
                .map(|a| (0x4000_c000..=0x4000_cfff).contains(&a.addr))
                .unwrap_or(false);
            (mm.total_reads, is_timer)
        };
        let (streak, mmio_reads_in_streak) = {
            let tr = st.pc_hits.entry(addr).or_default();
            if tr.streak == 0 || total_steps.saturating_sub(tr.last_step) > 64 {
                tr.streak = 1;
                tr.mmio_reads_in_streak = 0;
                tr.last_mmio_reads = cur_mmio_reads;
                tr.last_step = total_steps;
            } else {
                tr.streak += 1;
                if cur_mmio_reads > tr.last_mmio_reads && !last_is_timer {
                    tr.mmio_reads_in_streak += cur_mmio_reads - tr.last_mmio_reads;
                }
                tr.last_mmio_reads = cur_mmio_reads;
                tr.last_step = total_steps;
            }
            (tr.streak, tr.mmio_reads_in_streak)
        };
        if streak > MMIO_POLL_THRESHOLD && mmio_reads_in_streak > 100 {
            st.loop_pc = Some((addr, streak));
            st.stop_reason = Some(format!("MMIO polling loop detected @ 0x{addr:08x} ({streak} hits)"));
            let _ = uc.emu_stop();
            return;
        }
        if streak > CPU_SPIN_THRESHOLD {
            st.loop_pc = Some((addr, streak));
            st.stop_reason = Some(format!("CPU spin loop detected @ 0x{addr:08x} ({streak} hits)"));
            let _ = uc.emu_stop();
            return;
        }

        if st.burst_steps >= st.burst_limit {
            let _ = uc.emu_stop();
            return;
        }

        if !st.in_handler && !in_it_block(uc) && mmio.borrow().pendsv_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                // Only enter PendSV if _kernel.ready_q.cache ([_kernel + 0x1c]) is non-NULL
                let mut cache_ptr = [0u8; 4];
                let has_next = uc.mem_read(0x3800_a158, &mut cache_ptr).is_ok()
                    && u32::from_le_bytes(cache_ptr) != 0;
                mmio.borrow_mut().pendsv_pending = false;
                if has_next {
                    st.pending_exception = Some(14);
                    let _ = uc.emu_stop();
                    return;
                }
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().sdma2_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                let trig = {
                    let mut mm = mmio.borrow_mut();
                    mm.sdma2_irq_pending = false;
                    mm.sdma2_trigger.take()
                };
                if let Some((ctl, dst, src, len)) = trig {
                    let (dst_cpu, src_cpu) = {
                        let mm = mmio.borrow();
                        execute_sdma2(uc, &mm, ctl, dst, src, len);
                        (dma_to_cpu_addr(dst), dma_to_cpu_addr(src))
                    };
                    // Track full 466x466 RGB565 framebuffer assembled in PSRAM from SRAM DE bands.
                    let row_bytes = 466 * 2;
                    let fb_bytes = (466 * 466 * 2) as u64;
                    if (ctl & 0x0100_0000) == 0
                        && (0x3800_0000..0x3880_0000).contains(&dst_cpu)
                        && (0x2ff0_0000..0x3010_0000).contains(&src_cpu)
                        && len > 0
                        && (len as usize) % row_bytes == 0
                    {
                        let mut mm = mmio.borrow_mut();
                        let reset_base = match mm.psram_fb_addr {
                            None => true,
                            Some(b) => dst_cpu < b || dst_cpu >= b + fb_bytes,
                        };
                        if reset_base {
                            mm.psram_fb_addr = Some(dst_cpu);
                        }
                        mm.psram_fb_seq += 1;
                    }
                }
                st.pending_exception = Some(55); // IRQ 39 (dma2d_lite_acts / SDMA ch2)
                let _ = uc.emu_stop();
                return;
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().de_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                let trig = {
                    let mut mm = mmio.borrow_mut();
                    mm.de_irq_pending = false;
                    mm.de_wb_trigger.take()
                };
                if let Some((wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl)) = trig {
                    let mm = mmio.borrow();
                    composite_de_frame(uc, &mm, wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl);
                }
                st.pending_exception = Some(65); // IRQ 49 (de_acts)
                let _ = uc.emu_stop();
                return;
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().lcdc_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().lcdc_irq_pending = false;
                st.pending_exception = Some(59); // IRQ 43 (lcdc_acts)
                let _ = uc.emu_stop();
                return;
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().pmuadc_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().pmuadc_irq_pending = false;
                st.pending_exception = Some(67);
                let _ = uc.emu_stop();
                return;
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().timer0_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().timer0_irq_pending = false;
                st.pending_exception = Some(18);
                let _ = uc.emu_stop();
                return;
            }
        }
        if !st.in_handler
            && !st.display_ready
            && !in_it_block(uc)
            && total_steps >= 1_850_000
            && total_steps % 50_000 == 0
            && (mmio.borrow().nvic_iser0 & (1 << 2)) != 0
        {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut()
                    .regs
                    .entry(0x4000_c100)
                    .and_modify(|v| *v |= 0x4)
                    .or_insert(0x4);
                st.pending_exception = Some(18);
                let _ = uc.emu_stop();
            }
        }
    })
    .map_err(|e| anyhow!("add_code_hook failed: {e:?}"))?;
    Ok(())
}

fn attach_intr_hook(uc: &mut Unicorn<'static, ()>, state: Rc<RefCell<HookState>>) -> Result<()> {
    uc.add_intr_hook(move |uc, intno| {
        let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0) as u32;
        if (pc as u64 & 0xffff_ffe0) == 0xffff_ffe0 {
            let _ = uc.emu_stop();
            return;
        }
        let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0) as u32;
        let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;
        let mut st = state.borrow_mut();
        if st.rom_calls.len() < 256 {
            st.rom_calls
                .push(format!("[INTR] intno={intno} pc=0x{pc:08x} sp=0x{sp:08x} lr=0x{lr:08x}"));
        }
    })
    .map_err(|e| anyhow!("add_intr_hook failed: {e:?}"))?;
    Ok(())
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
    last_logged_mmio: usize,
}

impl EmulatorSession {
    pub fn new(ota: OtaImage) -> Result<Self> {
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

        let (mut uc, mmio, nor) = setup_unicorn(&ota)?;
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
        let hook_state = Rc::new(RefCell::new(HookState {
            hard_fault_pc: Some(hf),
            ..Default::default()
        }));
        attach_code_hook(&mut uc, Rc::clone(&hook_state), Rc::clone(&mmio), Rc::clone(&nor))?;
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
            last_logged_mmio: 0,
        })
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
                if was_wfi && !in_handler && timer_enabled {
                    let display_ready = self.boot_stage == BootStage::DisplayReady
                        || self
                            .hook_state
                            .borrow()
                            .rom_calls
                            .iter()
                            .any(|l| l.contains("[GPU] power on"));
                    if display_ready {
                        self.idle_wfi_hits += 1;
                        let vtor = {
                            let mut mm = self.mmio.borrow_mut();
                            mm.advance_timer(32_000);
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
        *self = Self::new(ota)?;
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

    pub fn fb_info(&self) -> (Option<u64>, usize) {
        let mm = self.mmio.borrow();
        if let Some(psram_fb) = mm.psram_fb_addr {
            (Some(psram_fb), mm.psram_fb_seq)
        } else {
            (mm.fb_addr, mm.fb_frame_count)
        }
    }

    pub fn read_framebuffer_rgba(&self, width: usize, height: usize) -> Option<Vec<u8>> {
        let fb_addr = {
            let mm = self.mmio.borrow();
            mm.psram_fb_addr.or(mm.fb_addr)?
        };
        let byte_len = width * height * 2;
        let raw = self.uc.mem_read_as_vec(fb_addr, byte_len).ok()?;
        if !raw.iter().any(|&b| b != 0) {
            return None;
        }
        let mut rgba = vec![0u8; width * height * 4];
        let cx = (width as f32) * 0.5;
        let cy = (height as f32) * 0.5;
        let r_sq = cx * cx;
        for y in 0..height {
            let dy = (y as f32 + 0.5) - cy;
            for x in 0..width {
                let dx = (x as f32 + 0.5) - cx;
                let idx = y * width + x;
                let out = idx * 4;
                if dx * dx + dy * dy > r_sq {
                    rgba[out + 3] = 0;
                    continue;
                }
                let p = u16::from_le_bytes([raw[idx * 2], raw[idx * 2 + 1]]);
                let r = (((p >> 11) & 0x1f) as u32 * 255 / 31) as u8;
                let g = (((p >> 5) & 0x3f) as u32 * 255 / 63) as u8;
                let b = ((p & 0x1f) as u32 * 255 / 31) as u8;
                rgba[out] = r;
                rgba[out + 1] = g;
                rgba[out + 2] = b;
                rgba[out + 3] = 255;
            }
        }
        Some(rgba)
    }
}

fn decode_rgb565_to_rgba(raw: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; width * height * 4];
    let cx = (width as f32) * 0.5;
    let cy = (height as f32) * 0.5;
    let r_sq = cx * cx;
    for y in 0..height {
        let dy = (y as f32 + 0.5) - cy;
        for x in 0..width {
            let dx = (x as f32 + 0.5) - cx;
            let idx = y * width + x;
            let out = idx * 4;
            if dx * dx + dy * dy > r_sq {
                rgba[out + 3] = 0;
                continue;
            }
            let p = u16::from_le_bytes([raw[idx * 2], raw[idx * 2 + 1]]);
            rgba[out] = (((p >> 11) & 0x1f) as u32 * 255 / 31) as u8;
            rgba[out + 1] = (((p >> 5) & 0x3f) as u32 * 255 / 63) as u8;
            rgba[out + 2] = ((p & 0x1f) as u32 * 255 / 31) as u8;
            rgba[out + 3] = 255;
        }
    }
    rgba
}

fn execute_oneshot(
    mut uc: Unicorn<'static, ()>,
    mmio: Rc<RefCell<MmioState>>,
    nor: Rc<RefCell<Option<NorFlashImage>>>,
    start_pc: u64,
    end_pc: u64,
    hard_fault_pc: Option<u64>,
    max_steps: usize,
    capture_fb: bool,
    skip_oobe: bool,
) -> Result<(RunReport, Option<Vec<u8>>)> {
    let hook_state = Rc::new(RefCell::new(HookState {
        burst_steps: 0,
        burst_limit: max_steps,
        hard_fault_pc,
        skip_oobe,
        ..Default::default()
    }));
    attach_code_hook(&mut uc, Rc::clone(&hook_state), Rc::clone(&mmio), nor)?;
        attach_intr_hook(&mut uc, Rc::clone(&hook_state))?;

    let mut cur_pc = start_pc;
    let mut emu_res = Ok(());
    let mut exc_iters = 0usize;
    loop {
        let (remaining, already_stopped) = {
            let st = hook_state.borrow();
            (st.burst_limit.saturating_sub(st.burst_steps), st.stop_reason.is_some())
        };
        if remaining == 0 || already_stopped {
            break;
        }
        emu_res = uc.emu_start(cur_pc | 1, end_pc, 1_000_000, remaining);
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
    let mut mm = mmio.borrow_mut();
    let auto_unblocks = std::mem::take(&mut mm.auto_events);
    let fb_addr = mm.psram_fb_addr.or(mm.fb_addr);
    let fb_rgba = if capture_fb {
        fb_addr.and_then(|addr| {
            let raw = uc.mem_read_as_vec(addr, 466 * 466 * 2).ok()?;
            if !raw.iter().any(|&b| b != 0) {
                return None;
            }
            Some(decode_rgb565_to_rgba(&raw, 466, 466))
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
    let (mut uc, mmio, nor) = setup_unicorn(ota)?;
    uc.reg_write(RegisterARM::SP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::MSP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write MSP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, 0xffff_ffff)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

    let reset = ota.vectors.reset_handler as u64;
    let hf = (ota.vectors.hard_fault & !1) as u64;
    execute_oneshot(uc, mmio, nor, reset, 0xffff_fffe, Some(hf), max_steps, capture_fb, skip_oobe)
}

pub fn run_function(ota: &OtaImage, addr: u64, args: &[u32], max_steps: usize) -> Result<RunReport> {
    let (mut uc, mmio, nor) = setup_unicorn(ota)?;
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
    Ok(execute_oneshot(uc, mmio, nor, addr, RETURN_SENTINEL, Some(hf), max_steps, false, false)?.0)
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
    use std::path::Path;

    #[test]
    fn step_n_boots_cleanly_past_20m_equivalent_bursts() {
        let ota_path = Path::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
        );
        let ota = OtaImage::from_file(ota_path).expect("load v1.0.6 ota");
        let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
        assert!(session.boot_ok, "expected boot_ok == true");

        for burst in 0..850 {
            session.step_n(25_000).expect("step_n ok");
            if session.stop_reason.is_some() {
                panic!(
                    "Emulator faulted at burst {burst}, step {}, pc=0x{:08x}, reason={:?}",
                    session.total_steps, session.pc, session.stop_reason
                );
            }
        }

        assert_eq!(
            session.boot_stage,
            BootStage::DisplayReady,
            "expected DisplayReady ([GPU] power on), got {:?} after {} steps",
            session.boot_stage,
            session.total_steps
        );
        assert!(session.stop_reason.is_none());
        assert!(session.idle_wfi_hits > 0, "expected calm WFI idle ticks after DisplayReady");
    }

    #[test]
    fn step_n_survives_long_idle_past_5m_steps() {
        let ota_path = Path::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
        );
        let ota = OtaImage::from_file(ota_path).expect("load v1.0.6 ota");
        let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
        assert!(session.boot_ok);

        let mut bursts = 0usize;
        while session.total_steps < 6_000_000 && bursts < 50_000 {
            session.step_n(25_000).expect("step_n ok");
            bursts += 1;
            if session.stop_reason.is_some() {
                panic!(
                    "Emulator faulted at burst {bursts}, step {}, pc=0x{:08x}, reason={:?}",
                    session.total_steps, session.pc, session.stop_reason
                );
            }
        }

        assert!(
            session.total_steps >= 6_000_000,
            "expected >= 6M steps, got {} after {bursts} bursts",
            session.total_steps
        );
        assert_eq!(session.boot_stage, BootStage::DisplayReady);
        assert!(session.stop_reason.is_none());
    }

    const PATCHED_OTA_PATH: &str =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota");
    const WORKER_ADDR: u64 = 0x1005_c250;
    const G_PART_TABLE_PTR: u64 = 0x3801_c9c4;
    const SPI_FLASH_DEV_PTR: u64 = 0x3801_2af4;
    const PART_TABLE_BASE: u64 = 0x3805_0000;
    const FAKE_DEV_ADDR: u64 = 0x3805_1000;
    const FAKE_API_ADDR: u64 = 0x3805_1040;
    const UPLOAD_STUB: u64 = 0x2ff8_0000;
    const READ_STUB: u64 = 0x2ff8_0010;

    fn load_patched_ota() -> Option<OtaImage> {
        let p = Path::new(PATCHED_OTA_PATH);
        if !p.exists() {
            eprintln!("skipping patched worker test: {} not present", p.display());
            return None;
        }
        Some(OtaImage::from_file(p).expect("load patched flashdump ota"))
    }

    fn write_part_entry(
        uc: &mut Unicorn<'static, ()>,
        idx: usize,
        id: u8,
        flags: u8,
        nor_offset: u32,
        size: u32,
    ) {
        let mut entry = [0u8; 0x18];
        entry[0x09] = id;
        entry[0x0a] = flags;
        entry[0x0c..0x10].copy_from_slice(&nor_offset.to_le_bytes());
        entry[0x10..0x14].copy_from_slice(&size.to_le_bytes());
        uc.mem_write(PART_TABLE_BASE + 0x10 + (idx as u64) * 0x18, &entry)
            .expect("write part entry");
    }

    fn synthetic_flash_byte(off: u32) -> u8 {
        ((off.wrapping_mul(37)) ^ (off >> 5) ^ 0xA5) as u8
    }

    #[derive(Default)]
    struct WorkerCapture {
        uploads: Vec<(u32, Vec<u8>)>,
        reads: Vec<(u32, u32, u32)>,
        upload_limit: Option<usize>,
        read_error: Option<i32>,
    }

    fn run_worker_with_mocks(
        ota: &OtaImage,
        upload_cb: u32,
        ctx: u32,
        op: u32,
        setup: impl FnOnce(&mut Unicorn<'static, ()>),
        cap: Rc<RefCell<WorkerCapture>>,
    ) -> u32 {
        let (mut uc, _mmio, _nor) = setup_unicorn(ota).expect("setup_unicorn");
        uc.mem_write(UPLOAD_STUB, &[0x70, 0x47]).expect("write upload bx lr");
        uc.mem_write(READ_STUB, &[0x70, 0x47]).expect("write read bx lr");

        let cap_hook = Rc::clone(&cap);
        uc.add_code_hook(UPLOAD_STUB, READ_STUB + 2, move |uc, addr, _size| {
            if addr == UPLOAD_STUB {
                let c = uc.reg_read(RegisterARM::R0).unwrap() as u32;
                let buf_ptr = uc.reg_read(RegisterARM::R1).unwrap();
                let len = uc.reg_read(RegisterARM::R2).unwrap() as usize;
                let mut data = vec![0u8; len];
                uc.mem_read(buf_ptr, &mut data).expect("read upload buf");
                let mut st = cap_hook.borrow_mut();
                st.uploads.push((c, data));
                let ret = if let Some(limit) = st.upload_limit {
                    if st.uploads.len() >= limit { 0 } else { 1 }
                } else {
                    1
                };
                uc.reg_write(RegisterARM::R0, ret).expect("set upload ret");
            } else if addr == READ_STUB {
                let dev = uc.reg_read(RegisterARM::R0).unwrap() as u32;
                let off = uc.reg_read(RegisterARM::R1).unwrap() as u32;
                let dst = uc.reg_read(RegisterARM::R2).unwrap();
                let len = uc.reg_read(RegisterARM::R3).unwrap() as u32;
                let mut st = cap_hook.borrow_mut();
                st.reads.push((dev, off, len));
                if let Some(err) = st.read_error {
                    uc.reg_write(RegisterARM::R0, err as u32 as u64)
                        .expect("set read err");
                } else {
                    let bytes: Vec<u8> = (0..len).map(|i| synthetic_flash_byte(off + i)).collect();
                    uc.mem_write(dst, &bytes).expect("write fake flash read");
                    uc.reg_write(RegisterARM::R0, 0).expect("set read ok");
                }
            }
        })
        .expect("add stub hook");

        setup(&mut uc);

        uc.reg_write(RegisterARM::SP, 0x2ff7_8000).expect("SP");
        uc.reg_write(RegisterARM::LR, RETURN_SENTINEL | 1).expect("LR");
        uc.reg_write(RegisterARM::R0, upload_cb as u64).expect("R0");
        uc.reg_write(RegisterARM::R1, ctx as u64).expect("R1");
        uc.reg_write(RegisterARM::R2, op as u64).expect("R2");
        uc.emu_start(WORKER_ADDR | 1, RETURN_SENTINEL, 0, 100_000)
            .expect("emu_start worker");
        uc.reg_read(RegisterARM::R0).expect("read return R0") as u32
    }

    fn install_fake_flash_dev(uc: &mut Unicorn<'static, ()>) {
        uc.mem_write(SPI_FLASH_DEV_PTR, &(FAKE_DEV_ADDR as u32).to_le_bytes())
            .expect("write spi_flash dev ptr");
        uc.mem_write(FAKE_DEV_ADDR + 8, &(FAKE_API_ADDR as u32).to_le_bytes())
            .expect("write dev->api");
        uc.mem_write(FAKE_API_ADDR, &((READ_STUB as u32) | 1).to_le_bytes())
            .expect("write api->read");
    }

    #[test]
    fn flash_dump_worker_op0_streams_part_table() {
        let Some(ota) = load_patched_ota() else { return };
        let table: Vec<u8> = (0..0x300u32)
            .map(|i| ((i.wrapping_mul(13)) ^ 0x5A) as u8)
            .collect();
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        let rc = run_worker_with_mocks(
            &ota,
            (UPLOAD_STUB as u32) | 1,
            0xdead_beef,
            0,
            |uc| {
                uc.mem_write(PART_TABLE_BASE, &table).expect("write table");
                uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                    .expect("write g_part_table");
            },
            Rc::clone(&cap),
        );
        assert_eq!(rc, 0);
        let st = cap.borrow();
        let chunk_lens: Vec<usize> = st.uploads.iter().map(|(_, b)| b.len()).collect();
        assert_eq!(chunk_lens, vec![240, 240, 240, 48]);
        assert!(st.uploads.iter().all(|(c, _)| *c == 0xdead_beef));
        let streamed: Vec<u8> = st.uploads.iter().flat_map(|(_, b)| b.clone()).collect();
        assert_eq!(streamed, table);
        assert!(st.reads.is_empty());
    }

    #[test]
    fn flash_dump_worker_op10_streams_partition_via_real_lookup() {
        let Some(ota) = load_patched_ota() else { return };
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        let rc = run_worker_with_mocks(
            &ota,
            (UPLOAD_STUB as u32) | 1,
            0x1234_5678,
            10,
            |uc| {
                uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                    .expect("write g_part_table");
                // Set active image address inside mirrored slot 0 entry to exercise real 0x1003b24c match
                uc.mem_write(0x2ff6_0008, &0x1000_0000u32.to_le_bytes())
                    .expect("write cur img addr");
                write_part_entry(uc, 0, 2, 0x00, 0x1000_0000, 0x0020_0000);
                // Partition 10 (/NOR:A) with flags=0x0f (shared / non-mirrored)
                write_part_entry(uc, 1, 10, 0x0f, 0x0010_0000, 500);
                install_fake_flash_dev(uc);
            },
            Rc::clone(&cap),
        );
        assert_eq!(rc, 0);
        let st = cap.borrow();
        assert_eq!(
            st.reads,
            vec![
                (FAKE_DEV_ADDR as u32, 0x0010_0000, 240),
                (FAKE_DEV_ADDR as u32, 0x0010_00f0, 240),
                (FAKE_DEV_ADDR as u32, 0x0010_01e0, 20),
            ]
        );
        let chunk_lens: Vec<usize> = st.uploads.iter().map(|(_, b)| b.len()).collect();
        assert_eq!(chunk_lens, vec![240, 240, 20]);
        assert!(st.uploads.iter().all(|(c, _)| *c == 0x1234_5678));
        let streamed: Vec<u8> = st.uploads.iter().flat_map(|(_, b)| b.clone()).collect();
        let expected: Vec<u8> = (0..500u32).map(|i| synthetic_flash_byte(0x0010_0000 + i)).collect();
        assert_eq!(streamed, expected);
    }

    #[test]
    fn flash_dump_worker_error_paths_and_patch_a_bytes() {
        let Some(ota) = load_patched_ota() else { return };
        let xip = ota.zephyr_xip_bytes();
        // Patch A instructions preserved in XIP
        assert_eq!(&xip[0x3dc38..0x3dc3a], &[0x0c, 0x46]); // mov r4, r1
        assert_eq!(&xip[0x3dc54..0x3dc56], &[0x00, 0xbf]); // nop
        assert_eq!(&xip[0x3dc56..0x3dc58], &[0xec, 0x61]); // str r4, [r5, #0x1c]

        // Null upload_cb -> -22
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(&ota, 0, 0, 0, |_| {}, cap),
            (-22i32) as u32
        );

        // op=0 with null g_part_table -> -2
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(&ota, (UPLOAD_STUB as u32) | 1, 0, 0, |_| {}, cap),
            (-2i32) as u32
        );

        // op=99 missing partition -> -2
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                99,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 500);
                },
                cap,
            ),
            (-2i32) as u32
        );

        // op=10 with null spi_flash dev -> -19
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                10,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 500);
                },
                cap,
            ),
            (-19i32) as u32
        );

        // op=10 with flash read error -> -5 and 0 uploads
        let cap = Rc::new(RefCell::new(WorkerCapture {
            read_error: Some(-5),
            ..Default::default()
        }));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                10,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 500);
                    install_fake_flash_dev(uc);
                },
                Rc::clone(&cap),
            ),
            (-5i32) as u32
        );
        assert!(cap.borrow().uploads.is_empty());

        // op=10 with upload abort on chunk 2 -> -4 and stops at 2 uploads
        let cap = Rc::new(RefCell::new(WorkerCapture {
            upload_limit: Some(2),
            ..Default::default()
        }));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                10,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 720);
                    install_fake_flash_dev(uc);
                },
                Rc::clone(&cap),
            ),
            (-4i32) as u32
        );
        assert_eq!(cap.borrow().uploads.len(), 2);

        // op=0 with upload abort on chunk 1 -> -4
        let cap = Rc::new(RefCell::new(WorkerCapture {
            upload_limit: Some(1),
            ..Default::default()
        }));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                0,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                },
                Rc::clone(&cap),
            ),
            (-4i32) as u32
        );
        assert_eq!(cap.borrow().uploads.len(), 1);
    }

    #[test]
    fn real_firmware_renders_zeblaze_welcome_logo_via_rom_lz4_and_de() {
        let ota_path = Path::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
        );
        let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
        if !ota_path.exists() || !nor_path.exists() {
            eprintln!("skipping real welcome logo test: OTA or NOR dump not present");
            return;
        }
        let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
        let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
        // Stop right after the 4 initial welcome-logo SDMA2 bands complete (before launcher overwrites them).
        for _ in 0..250 {
            session.step_n(25_000).expect("step_n ok");
            if session.stop_reason.is_some() {
                panic!("faulted at step {}: {:?}", session.total_steps, session.stop_reason);
            }
            if session.mmio.borrow().psram_fb_seq >= 4 {
                break;
            }
        }
        assert!(
            session.mmio.borrow().fb_frame_count >= 4,
            "expected DE frames including logo blend"
        );
        let l2 = session
            .uc
            .mem_read_as_vec(0x3802_4640, 304 * 82 * 3)
            .expect("read decoded logo");
        let l2_nz = l2.iter().filter(|&&b| b != 0).count();
        assert_eq!(l2_nz, 40_052, "unexpected LZ4-decoded welcome logo non-zero byte count");

        let wb1 = session
            .uc
            .mem_read_as_vec(0x2ffb_d040, 466 * 155 * 2)
            .expect("read DE wb1 buffer");
        let wb1_nz = wb1.iter().filter(|&&b| b != 0).count();
        assert!(wb1_nz > 10_000, "expected blended logo pixels in wb1, got {wb1_nz}");

        let (fb_ptr, fb_seq) = session.fb_info();
        assert_eq!(fb_ptr, Some(0x3813_7040), "expected full PSRAM framebuffer base");
        assert!(fb_seq >= 4, "expected all 4 SDMA2 bands copied");
        let rgba = session
            .read_framebuffer_rgba(466, 466)
            .expect("read 466x466 RGBA framebuffer");
        assert_eq!(rgba.len(), 466 * 466 * 4);
        let lit_px = rgba.chunks_exact(4).filter(|p| p[0] > 0 || p[1] > 0 || p[2] > 0).count();
        assert!(lit_px > 2_000, "expected lit logo pixels in 466x466 RGBA framebuffer, got {lit_px}");

        // Verify wb0 (0x2ff8_8000) was NOT polluted by disabled DE layers.
        let wb0 = session
            .uc
            .mem_read_as_vec(0x2ff8_8000, 466 * 155 * 2)
            .expect("read DE wb0 buffer");
        let wb0_nz = wb0.iter().filter(|&&b| b != 0).count();
        assert_eq!(wb0_nz, 0, "expected wb0 clear band to remain black when DE_CTL layer bits are 0");
    }

    #[test]
    fn real_firmware_boots_launcher_and_renders_view_76() {
        let ota_path = Path::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
        );
        let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
        if !ota_path.exists() || !nor_path.exists() {
            eprintln!("skipping real launcher test: OTA or NOR dump not present");
            return;
        }
        let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
        let (report, fb_rgba) =
            run_boot_with_fb(&ota, 200_000_000, true, false).expect("run_boot_with_fb");
        assert_eq!(report.fb_addr, Some(0x3813_7040), "expected full 466x466 PSRAM fb");
        assert!(report.fb_frame_count >= 8, "expected view 76 frame updates, got {}", report.fb_frame_count);
        let rgba = fb_rgba.expect("expected captured 466x466 RGBA framebuffer");
        assert_eq!(rgba.len(), 466 * 466 * 4);
        let px_lum = |x: usize, y: usize| -> u32 {
            let i = (y * 466 + x) * 4;
            rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32
        };
        // Globe icon (top-left of "Language" header, ~x=135..175, y=40..78) must have lit white pixels.
        let globe_lit = (40..78)
            .flat_map(|y| (135..175).map(move |x| (x, y)))
            .filter(|&(x, y)| px_lum(x, y) > 400)
            .count();
        assert!(globe_lit > 120, "expected globe icon pixels in language_view header, got {globe_lit}");
        // Card interior (#101010 = rgb(16,16,16)) around (x=100..140, y=180..250) must be uniform dark grey, not black.
        let card_fill_px = (180..250)
            .flat_map(|y| (100..140).map(move |x| (x, y)))
            .filter(|&(x, y)| px_lum(x, y) >= 30 && px_lum(x, y) <= 90)
            .count();
        assert!(card_fill_px > 2_000, "expected #101010 card fill via DE_CTL bit 5, got {card_fill_px}");
        // Selected "English" text rendered via ROM strcat (0x7054) + sans40.font inside card center.
        let english_lit = (195..255)
            .flat_map(|y| (160..310).map(move |x| (x, y)))
            .filter(|&(x, y)| px_lum(x, y) > 400)
            .count();
        assert!(english_lit > 600, "expected 'English' text pixels inside language card, got {english_lit}");
        // Unselected "Deutsch" text rendered in muted grey below "English".
        let deutsch_lit = (260..310)
            .flat_map(|y| (150..315).map(move |x| (x, y)))
            .filter(|&(x, y)| px_lum(x, y) > 120 && px_lum(x, y) < 400)
            .count();
        assert!(deutsch_lit > 300, "expected 'Deutsch' text pixels inside language card, got {deutsch_lit}");
    }

    #[test]
    fn real_firmware_boots_dial_ui_view_59() {
        let ota_path = Path::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
        );
        let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
        if !ota_path.exists() || !nor_path.exists() {
            eprintln!("skipping real dial_ui test: OTA or NOR dump not present");
            return;
        }
        let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
        let (report, fb_rgba) =
            run_boot_with_fb(&ota, 200_000_000, true, true).expect("run_boot_with_fb skip_oobe");
        assert_eq!(report.fb_addr, Some(0x3813_7040), "expected full 466x466 PSRAM fb");
        assert!(report.fb_frame_count >= 8, "expected dial_ui frame updates, got {}", report.fb_frame_count);
        let rgba = fb_rgba.expect("expected captured 466x466 RGBA framebuffer");
        assert_eq!(rgba.len(), 466 * 466 * 4);
        let px_lum = |x: usize, y: usize| -> u32 {
            let i = (y * 466 + x) * 4;
            rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32
        };
        // Full chronograph dial should fill the circular watchface with varied colors.
        let non_black = rgba
            .chunks_exact(4)
            .filter(|p| p[3] == 255 && (p[0] > 8 || p[1] > 8 || p[2] > 8))
            .count();
        assert!(non_black > 140_000, "expected rich CW06G_187_04@LC dial pixels, got {non_black}");
        // Minute + rose-gold second hands centered at (233, 233) pointing straight up to 12 o'clock.
        let hand_12_lit = (60..210)
            .filter(|&y| px_lum(233, y) > 400)
            .count();
        assert!(hand_12_lit > 100, "expected vertical 12 o'clock minute/second hand at x=233, got {hand_12_lit}");
        // Hour hand centered at (233, 233) pointing to 4 o'clock (~120 deg -> dx=+87, dy=+50 -> (320, 283)).
        let hour_4_lit = (275..295)
            .flat_map(|y| (300..335).map(move |x| (x, y)))
            .filter(|&(x, y)| px_lum(x, y) > 350)
            .count();
        assert!(hour_4_lit > 80, "expected 4 o'clock hour hand from ROM 0x70d0/0x70ec, got {hour_4_lit}");
    }
}
