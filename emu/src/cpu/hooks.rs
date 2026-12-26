use super::bus::SharedBus;
use super::display::dma_to_cpu_addr;
use super::engines::{BtEngine, GpuEngine};
use super::exc::in_it_block;
use super::recomp;
use super::{HookState, CPU_SPIN_THRESHOLD, MMIO_POLL_THRESHOLD};
use crate::flash::NorFlashImage;
use crate::mmio::MmioState;
use crate::rom::{
    handle_rom_stub, handle_spinor_stub, ROM_STUB_BASE, ROM_STUB_END, SPINOR_STUB_BASE,
    SPINOR_STUB_END,
};
use anyhow::{anyhow, Result};
use std::cell::RefCell;
use std::rc::Rc;
use unicorn_engine::{RegisterARM, Unicorn};

pub(super) fn attach_code_hook(
    uc: &mut Unicorn<'static, ()>,
    state: Rc<RefCell<HookState>>,
    mmio: Rc<RefCell<MmioState>>,
    nor: Rc<RefCell<Option<NorFlashImage>>>,
    gpu: Rc<RefCell<GpuEngine>>,
    bt: Rc<RefCell<BtEngine>>,
    bus: SharedBus,
) -> Result<()> {
    let profile = state.borrow().profile;
    let hard_fault_pc = state.borrow().hard_fault_pc;

    // 1. Address-exact profile hooks (zero overhead on all other instructions).
    if let (Some(call_addr), Some(bind_addr)) = (profile.bind_is_bound_call, profile.bind_state_addr)
    {
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(call_addr, call_addr, move |uc, _addr, _size| {
            if st_ref.borrow().skip_oobe {
                let _ = uc.mem_write(bind_addr, &[2u8]);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(bind_is_bound) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.ble_is_connected_addr {
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            if st_ref.borrow().simulated_pair {
                let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
                let _ = uc.reg_write(RegisterARM::R0, 1);
                let _ = uc.reg_write(RegisterARM::PC, lr);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(ble_is_connected) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.k_thread_priority_set_addr {
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, addr, _size| {
            if st_ref.borrow().in_thumb_call {
                let prio = uc.reg_read(RegisterARM::R1).unwrap_or(0) as i32;
                if prio == 15 {
                    let _ = uc.reg_write(RegisterARM::PC, (addr + 0x48) | 1);
                }
            }
        })
        .map_err(|e| anyhow!("add_code_hook(k_thread_priority_set) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.gui_thread_check_addr {
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, addr, _size| {
            if st_ref.borrow().in_thumb_call {
                // Skip false-positive `"%s called in thread 0x%x"` print during synchronous
                // `call_thumb_fn` on Zephyr's idle thread (jumps to `pop {r4, r5, r7, pc}`).
                let _ = uc.reg_write(RegisterARM::PC, (addr + 0x14) | 1);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(gui_thread_check) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.sw_lz4_addr {
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            let src = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            let dst = uc.reg_read(RegisterARM::R1).unwrap_or(0);
            let src_len = uc.reg_read(RegisterARM::R2).unwrap_or(0) as usize;
            let dst_cap = uc.reg_read(RegisterARM::R3).unwrap_or(0) as usize;
            if src != 0
                && dst != 0
                && src_len > 0
                && dst_cap > 0
                && src_len <= 2 * 1024 * 1024
                && dst_cap <= 2 * 1024 * 1024
            {
                if let Ok(in_buf) = uc.mem_read_as_vec(src, src_len) {
                    if let Some(dec) = crate::rom::lz4_decompress_block(&in_buf, dst_cap) {
                        let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
                        let _ = uc.mem_write(dst, &dec);
                        let _ = uc.reg_write(RegisterARM::R0, dec.len() as u64);
                        let _ = uc.reg_write(RegisterARM::PC, lr);
                    }
                }
            }
        })
        .map_err(|e| anyhow!("add_code_hook(sw_lz4) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.sw_memcpy_addr {
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            let dst = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            let src = uc.reg_read(RegisterARM::R1).unwrap_or(0);
            let len = uc.reg_read(RegisterARM::R2).unwrap_or(0) as usize;
            let overlap = dst < src.saturating_add(len as u64) && src < dst.saturating_add(len as u64);
            if !overlap && len > 0 && len <= 4 * 1024 * 1024 && dst != 0 && src != 0 {
                if let Ok(buf) = uc.mem_read_as_vec(src, len) {
                    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
                    let _ = uc.mem_write(dst, &buf);
                    // This routine returns `dst + len` in r0 (post-incremented ptr at 0x1009_1aec).
                    let _ = uc.reg_write(RegisterARM::R0, dst.wrapping_add(len as u64));
                    let _ = uc.reg_write(RegisterARM::PC, lr);
                }
            }
        })
        .map_err(|e| anyhow!("add_code_hook(sw_memcpy) failed: {e:?}"))?;
    }
    // Pure-Rust statically recompiled hot LVGL style lookup routines (zero-copy over SharedBus).
    // Note: keep all four behind `state.recomp_enabled` for differential verification against Unicorn.
    if let (Some(addr), Some(_), Some(_), Some(_)) = (
        profile.lv_obj_get_style_prop_addr,
        profile.lv_style_get_prop_addr,
        profile.lv_style_get_prop_flags_addr,
        profile.lv_style_prop_get_default_addr,
    ) {
        let bus_ref = bus.clone();
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            if !st_ref.borrow().recomp_enabled {
                return;
            }
            let obj = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
            let part = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
            let prop = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
            if let Some(val) = recomp::lv_obj_get_style_prop(&bus_ref, obj, part, prop) {
                let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
                let _ = uc.reg_write(RegisterARM::R0, val as u64);
                let _ = uc.reg_write(RegisterARM::PC, lr);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(lv_obj_get_style_prop) failed: {e:?}"))?;
    }
    if let (Some(addr), Some(_)) = (profile.lv_style_get_prop_addr, profile.lv_style_prop_get_default_addr) {
        let bus_ref = bus.clone();
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            if !st_ref.borrow().recomp_enabled {
                return;
            }
            let style = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
            let prop = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
            let out_ptr = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
            if let Some((res, _)) = recomp::lv_style_get_prop(&bus_ref, style, prop, Some(out_ptr)) {
                let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
                let _ = uc.reg_write(RegisterARM::R0, res as u64);
                let _ = uc.reg_write(RegisterARM::PC, lr);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(lv_style_get_prop) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.lv_style_get_prop_flags_addr {
        let bus_ref = bus.clone();
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            if !st_ref.borrow().recomp_enabled {
                return;
            }
            let prop = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
            if let Some(flags) = recomp::lv_style_get_prop_flags(&bus_ref, prop) {
                let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
                let _ = uc.reg_write(RegisterARM::R0, flags as u64);
                let _ = uc.reg_write(RegisterARM::PC, lr);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(lv_style_get_prop_flags) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.lv_style_prop_get_default_addr {
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            if !st_ref.borrow().recomp_enabled {
                return;
            }
            let prop = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            let _ = uc.reg_write(RegisterARM::R0, recomp::lv_style_prop_get_default(prop) as u64);
            let _ = uc.reg_write(RegisterARM::PC, lr);
        })
        .map_err(|e| anyhow!("add_code_hook(lv_style_prop_get_default) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.bt_ipc_sem_wait {
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(addr, addr, move |uc, addr, _size| {
            let _ = uc.reg_write(RegisterARM::PC, (addr + 4) | 1);
            let mut st = st_ref.borrow_mut();
            st.bt_cpu_ready = true;
            st.rom_calls
                .push(String::from("[EMU] Simulated BT CPU ready (skipped IPC sem)"));
        })
        .map_err(|e| anyhow!("add_code_hook(bt_ipc_sem_wait) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.main_recv_msg {
        let st_ref = Rc::clone(&state);
        let mm_ref = Rc::clone(&mmio);
        uc.add_code_hook(addr, addr, move |uc, addr, _size| {
            let inject = {
                let mut st = st_ref.borrow_mut();
                if st.bt_cpu_ready && !st.bt_msg_injected && mm_ref.borrow().psram_fb_seq >= 4 {
                    st.bt_msg_injected = true;
                    st.rom_calls.push(String::from(
                        "[EMU] Injected MSG_BT_ENGINE_READY (0x1d) -> start launcher",
                    ));
                    true
                } else {
                    false
                }
            };
            if inject {
                let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
                let _ = uc.mem_write(sp + 0x0a, &[0x1du8]);
                let _ = uc.reg_write(RegisterARM::R0, 1);
                let _ = uc.reg_write(RegisterARM::PC, (addr + 0x12) | 1);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(main_recv_msg) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.res_file_check_ret {
        let st_ref = Rc::clone(&state);
        let nor_ref = Rc::clone(&nor);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            if nor_ref.borrow().is_none() {
                let _ = uc.reg_write(RegisterARM::R0, 0);
                st_ref
                    .borrow_mut()
                    .rom_calls
                    .push(String::from("[EMU] Overrode _res_file_check() return -> 0"));
            }
        })
        .map_err(|e| anyhow!("add_code_hook(res_file_check_ret) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.plate_dial_ctx_hook {
        let mm_ref = Rc::clone(&mmio);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            let ctx = uc.reg_read(RegisterARM::R6).unwrap_or(0);
            if (0x3800_0000..0x3880_0000).contains(&ctx) {
                mm_ref.borrow_mut().plate_dial_ctx = Some(ctx);
            }
        })
        .map_err(|e| anyhow!("add_code_hook(plate_dial_ctx_hook) failed: {e:?}"))?;
    }
    if let Some(addr) = profile.surface_get_draw_buf_hook {
        let mm_ref = Rc::clone(&mmio);
        uc.add_code_hook(addr, addr, move |uc, _addr, _size| {
            let surf = uc.reg_read(RegisterARM::R4).unwrap_or(0);
            let buf = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            let mut b = [0u8; 4];
            if surf != 0 && buf != 0 && uc.mem_read(buf + 0x0c, &mut b).is_ok() {
                let data = u32::from_le_bytes(b) as u64;
                if (0x3800_0000..0x3880_0000).contains(&data) {
                    let mut mm = mm_ref.borrow_mut();
                    if let Some(slot) = mm.view_surfaces.iter_mut().find(|(s, _)| *s == surf) {
                        slot.1 = data;
                    } else if mm.view_surfaces.len() < 16 {
                        mm.view_surfaces.push((surf, data));
                    }
                }
            }
        })
        .map_err(|e| anyhow!("add_code_hook(surface_get_draw_buf_hook) failed: {e:?}"))?;
    }
    if let Some(hf) = hard_fault_pc {
        let st_ref = Rc::clone(&state);
        let mm_ref = Rc::clone(&mmio);
        uc.add_code_hook(hf, hf, move |uc, addr, _size| {
            let (cfsr, hfsr, mmfar, bfar) = {
                let mm = mm_ref.borrow();
                (
                    mm.regs.get(&0xe000_ed28).copied().unwrap_or(0) as u32,
                    mm.regs.get(&0xe000_ed2c).copied().unwrap_or(0) as u32,
                    mm.regs.get(&0xe000_ed34).copied().unwrap_or(0) as u32,
                    mm.regs.get(&0xe000_ed38).copied().unwrap_or(0) as u32,
                )
            };
            let diag = super::exc::decode_fault_status(cfsr, hfsr, mmfar, bfar);
            let mut st = st_ref.borrow_mut();
            st.stop_reason = Some(format!("hit HardFault handler @ 0x{addr:08x} [{diag}]"));
            let _ = uc.emu_stop();
        })
        .map_err(|e| anyhow!("add_code_hook(hard_fault) failed: {e:?}"))?;
    }

    // 2. Range-scoped hooks for virtual Mask ROM & SPI NOR stubs.
    {
        let st_ref = Rc::clone(&state);
        uc.add_code_hook(ROM_STUB_BASE, ROM_STUB_END.saturating_sub(1), move |uc, addr, _size| {
            if (addr - ROM_STUB_BASE) % 4 == 0 {
                if let Some(msg) = handle_rom_stub(uc, addr) {
                    st_ref.borrow_mut().rom_calls.push(msg);
                }
            }
        })
        .map_err(|e| anyhow!("add_code_hook(ROM_STUB) failed: {e:?}"))?;
    }
    {
        let st_ref = Rc::clone(&state);
        let nor_ref = Rc::clone(&nor);
        uc.add_code_hook(
            SPINOR_STUB_BASE,
            SPINOR_STUB_END.saturating_sub(1),
            move |uc, addr, _size| {
                if (addr - SPINOR_STUB_BASE) % 4 == 0 {
                    let mut nor_guard = nor_ref.borrow_mut();
                    if let Some(msg) = handle_spinor_stub(uc, addr, nor_guard.as_mut()) {
                        st_ref.borrow_mut().rom_calls.push(msg);
                    }
                }
            },
        )
        .map_err(|e| anyhow!("add_code_hook(SPINOR_STUB) failed: {e:?}"))?;
    }

    // 3. Basic-block hook for step accounting, spin detection, boot timer ticks, and IRQ delivery.
    uc.add_block_hook(0, u64::MAX, move |uc, addr, size| {
        let mut st = state.borrow_mut();
        let step_est = ((size as usize).clamp(2, 256) / 3).max(1);
        st.burst_steps += step_est;
        st.total_steps += step_est;
        st.block_count += 1;
        let total_steps = st.total_steps;
        let idx = st.recent_pc_idx;
        st.recent_pcs[idx] = addr;
        st.recent_pc_idx = (idx + 1) & 7;

        if (st.block_count & 7) == 0 {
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
                if tr.streak == 0 || total_steps.saturating_sub(tr.last_step) > 256 {
                    tr.streak = 8;
                    tr.mmio_reads_in_streak = 0;
                    tr.last_mmio_reads = cur_mmio_reads;
                    tr.last_step = total_steps;
                } else {
                    tr.streak += 8;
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
                st.stop_reason = Some(format!(
                    "MMIO polling loop detected @ 0x{addr:08x} ({streak} hits)"
                ));
                let _ = uc.emu_stop();
                return;
            }
            if streak > CPU_SPIN_THRESHOLD {
                st.loop_pc = Some((addr, streak));
                st.stop_reason = Some(format!(
                    "CPU spin loop detected @ 0x{addr:08x} ({streak} hits)"
                ));
                let _ = uc.emu_stop();
                return;
            }
        }

        if st.burst_steps >= st.burst_limit {
            let _ = uc.emu_stop();
            return;
        }
        let need_boot_tick = !st.display_ready
            && total_steps >= 1_850_000
            && total_steps.saturating_sub(st.last_boot_tick_step) >= 50_000;
        let in_handler = st.in_handler;
        let bt_pending = bt.borrow().irq_pending.load(std::sync::atomic::Ordering::Acquire);
        if in_handler || (!mmio.borrow().any_irq_pending() && !bt_pending && !need_boot_tick) {
            return;
        }
        drop(st);
        if let Some(exc_num) = take_pending_irq(uc, &state, &mmio, &gpu, &bt) {
            state.borrow_mut().pending_exception = Some(exc_num);
            let _ = uc.emu_stop();
            return;
        }
        if need_boot_tick && !in_it_block(uc) && (mmio.borrow().nvic_iser0 & (1 << 2)) != 0 {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                let mut st = state.borrow_mut();
                st.last_boot_tick_step = total_steps;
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
    .map_err(|e| anyhow!("add_block_hook failed: {e:?}"))?;
    Ok(())
}

/// Checks and consumes the highest-priority pending hardware IRQ / exception if unmasked.
pub(super) fn take_pending_irq(
    uc: &mut Unicorn<()>,
    state: &Rc<RefCell<HookState>>,
    mmio: &Rc<RefCell<MmioState>>,
    gpu: &Rc<RefCell<GpuEngine>>,
    bt: &Rc<RefCell<BtEngine>>,
) -> Option<u32> {
    let bt_pending = bt.borrow().irq_pending.load(std::sync::atomic::Ordering::Acquire);
    if state.borrow().in_handler
        || (!mmio.borrow().any_irq_pending() && !bt_pending)
        || in_it_block(uc)
    {
        return None;
    }
    let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
    let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
    let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
    if (ctrl & 2) == 0 || primask != 0 || basepri != 0 {
        return None;
    }
    if mmio.borrow().pendsv_pending {
        mmio.borrow_mut().pendsv_pending = false;
        return Some(14);
    }
    if mmio.borrow().de_irq_pending {
        // Hardware completion fence: wait for krono-gpu-de to finish all submitted DE/PATH_FILL
        // jobs so SRAM/PSRAM writes are visible before the M4F enters IRQ 49 (de_acts).
        gpu.borrow().wait_idle();
        mmio.borrow_mut().de_irq_pending = false;
        return Some(65); // IRQ 49 (de_acts)
    }
    if mmio.borrow().sdma2_irq_pending {
        // Hardware completion fence: wait for krono-gpu-de to finish queued DE + SDMA2 jobs
        // before the M4F enters IRQ 39 (dma2d_lite_acts / SDMA ch2).
        gpu.borrow().wait_idle();
        mmio.borrow_mut().sdma2_irq_pending = false;
        return Some(55); // IRQ 39 (dma2d_lite_acts / SDMA ch2)
    }
    if mmio.borrow().lcdc_irq_pending {
        mmio.borrow_mut().lcdc_irq_pending = false;
        return Some(59); // IRQ 43 (lcdc_acts)
    }
    if mmio.borrow().dma0_irq_pending.is_some() {
        let (irq, trig) = {
            let mut mm = mmio.borrow_mut();
            (mm.dma0_irq_pending.take(), mm.dma0_spi_trigger.take())
        };
        if let Some((src, dst, bc)) = trig {
            let n = (bc as usize).min(4096);
            if dst == 0x4003_0008 && n > 0 {
                let mut b = [0u8; 1];
                if uc.mem_read(dma_to_cpu_addr(src), &mut b).is_ok() {
                    mmio.borrow_mut().spi2_reg = b[0] & 0x7f;
                }
            } else if src == 0x4003_000c && n > 0 {
                let mut reg = mmio.borrow().spi2_reg;
                let mut rx = vec![0u8; n];
                for slot in &mut rx {
                    *slot = match reg {
                        0x0f => 0x33,
                        0x2d => 0x40,
                        _ => 0x00,
                    };
                    reg = reg.wrapping_add(1);
                }
                mmio.borrow_mut().spi2_reg = reg;
                let _ = uc.mem_write(dma_to_cpu_addr(dst), &rx);
            }
        }
        if let Some(irq_num) = irq {
            let enabled = if irq_num < 32 {
                (mmio.borrow().nvic_iser0 & (1 << irq_num)) != 0
            } else {
                (mmio.borrow().nvic_iser1 & (1 << (irq_num - 32))) != 0
            };
            if enabled {
                return Some(16 + irq_num);
            }
        }
    }
    if mmio.borrow().i2c0_irq_pending {
        mmio.borrow_mut().i2c0_irq_pending = false;
        if (mmio.borrow().nvic_iser0 & (1 << 18)) != 0 {
            return Some(34);
        }
    }
    if mmio.borrow().i2c1_irq_pending {
        mmio.borrow_mut().i2c1_irq_pending = false;
        if (mmio.borrow().nvic_iser0 & (1 << 19)) != 0 {
            return Some(35);
        }
    }
    if mmio.borrow().gpio_irq_pending {
        mmio.borrow_mut().gpio_irq_pending = false;
        if (mmio.borrow().nvic_iser1 & (1 << (37 - 32))) != 0 {
            return Some(53);
        }
    }
    if mmio.borrow().btc_irq_pending
        || bt
            .borrow()
            .irq_pending
            .swap(false, std::sync::atomic::Ordering::AcqRel)
    {
        mmio.borrow_mut().btc_irq_pending = false;
        let iser1 = mmio.borrow().nvic_iser1;
        if (iser1 & (1 << (56 - 32))) != 0 {
            return Some(72);
        } else if (iser1 & (1 << (50 - 32))) != 0 {
            return Some(66);
        }
    }
    if mmio.borrow().pmuadc_irq_pending {
        mmio.borrow_mut().pmuadc_irq_pending = false;
        return Some(67);
    }
    if mmio.borrow().timer0_irq_pending {
        mmio.borrow_mut().timer0_irq_pending = false;
        return Some(18);
    }
    None
}

pub(super) fn attach_intr_hook(
    uc: &mut Unicorn<'static, ()>,
    state: Rc<RefCell<HookState>>,
) -> Result<()> {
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
