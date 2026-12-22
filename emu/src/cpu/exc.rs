use super::VTOR_ADDR;
use anyhow::{anyhow, Result};
use unicorn_engine::{RegisterARM, Unicorn};

pub(super) fn in_it_block(uc: &Unicorn<()>) -> bool {
    let cpsr = uc.reg_read(RegisterARM::CPSR).unwrap_or(0) as u32;
    let it_state = ((cpsr >> 10) & 0x3f) | (((cpsr >> 25) & 0x3) << 6);
    it_state != 0
}

pub(super) fn enter_exception(uc: &mut Unicorn<()>, vtor: u64, exc_num: u32) -> Result<u64> {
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

pub(super) fn handle_exc_return(uc: &mut Unicorn<()>, exc_ret: u64) -> Result<u64> {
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

