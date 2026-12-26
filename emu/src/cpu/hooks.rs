use super::display::{composite_de_frame, dma_to_cpu_addr, execute_de_fill, execute_sdma2};
use super::exc::in_it_block;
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
) -> Result<()> {
    let profile = state.borrow().profile;
    uc.add_code_hook(0, u64::MAX, move |uc, addr, _size| {
        if let (Some(call_addr), Some(bind_addr)) =
            (profile.bind_is_bound_call, profile.bind_state_addr)
        {
            if addr == call_addr && state.borrow().skip_oobe {
                // Simulate a paired watch (bindinfo state == 2) so binding_view_init
                // still runs its setup callbacks and launcher opens dial_ui (view 59) instead of OOBE.
                let _ = uc.mem_write(bind_addr, &[2u8]);
            }
        }
        if profile.ble_is_connected_addr == Some(addr) && state.borrow().simulated_pair {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            let _ = uc.reg_write(RegisterARM::R0, 1);
            let _ = uc.reg_write(RegisterARM::PC, lr);
            return;
        }
        if profile.k_thread_priority_set_addr == Some(addr) && state.borrow().in_thumb_call {
            let prio = uc.reg_read(RegisterARM::R1).unwrap_or(0) as i32;
            if prio == 15 {
                // Skip Zephyr's `ASSERT(prio <= 14)` and tail-call the real priority setter
                // (`+0x48`: `b.w z_impl_k_thread_priority_set`) so idle_thread returns cleanly to 15.
                let _ = uc.reg_write(RegisterARM::PC, (addr + 0x48) | 1);
                return;
            }
        }
        if profile.bt_ipc_sem_wait == Some(addr) {
            let _ = uc.reg_write(RegisterARM::PC, (addr + 4) | 1);
            let mut st = state.borrow_mut();
            st.bt_cpu_ready = true;
            st.rom_calls.push(String::from("[EMU] Simulated BT CPU ready (skipped IPC sem)"));
            return;
        }
        if profile.main_recv_msg == Some(addr) {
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
                let _ = uc.reg_write(RegisterARM::PC, (addr + 0x12) | 1);
                return;
            }
        }
        if profile.res_file_check_ret == Some(addr) && nor.borrow().is_none() {
            let _ = uc.reg_write(RegisterARM::R0, 0);
            let mut st = state.borrow_mut();
            st.rom_calls.push(String::from("[EMU] Overrode _res_file_check() return -> 0"));
        }
        if profile.plate_dial_ctx_hook == Some(addr) {
            let ctx = uc.reg_read(RegisterARM::R6).unwrap_or(0);
            if (0x3800_0000..0x3880_0000).contains(&ctx) {
                mmio.borrow_mut().plate_dial_ctx = Some(ctx);
            }
        }
        if profile.surface_get_draw_buf_hook == Some(addr) {
            let surf = uc.reg_read(RegisterARM::R4).unwrap_or(0);
            let buf = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            let mut b = [0u8; 4];
            if surf != 0 && buf != 0 && uc.mem_read(buf + 0x0c, &mut b).is_ok() {
                let data = u32::from_le_bytes(b) as u64;
                if (0x3800_0000..0x3880_0000).contains(&data) {
                    let mut mm = mmio.borrow_mut();
                    if let Some(slot) = mm.view_surfaces.iter_mut().find(|(s, _)| *s == surf) {
                        slot.1 = data;
                    } else if mm.view_surfaces.len() < 16 {
                        mm.view_surfaces.push((surf, data));
                    }
                }
            }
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

        // Fast path: only run the HashMap spin/poll detector every 16 instructions (cuts ~140M
        // HashMap lookups during boot while still catching tight spin loops accurately).
        if (total_steps & 0x0f) == 0 {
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
                    tr.streak = 16;
                    tr.mmio_reads_in_streak = 0;
                    tr.last_mmio_reads = cur_mmio_reads;
                    tr.last_step = total_steps;
                } else {
                    tr.streak += 16;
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
        }

        if st.burst_steps >= st.burst_limit {
            let _ = uc.emu_stop();
            return;
        }

        // Single borrow fast-path: skip all 10 IRQ checks when nothing is pending (~99.99% of steps).
        if st.in_handler || !mmio.borrow().any_irq_pending() {
            return;
        }
        if !in_it_block(uc) && mmio.borrow().pendsv_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().pendsv_pending = false;
                st.pending_exception = Some(14);
                let _ = uc.emu_stop();
                return;
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().de_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                let (fill_trig, wb_trig) = {
                    let mut mm = mmio.borrow_mut();
                    mm.de_irq_pending = false;
                    (mm.de_fill_trigger.take(), mm.de_wb_trigger.take())
                };
                if let Some((dst_addr, dst_stride, size, color)) = fill_trig {
                    execute_de_fill(uc, dst_addr, dst_stride, size, color);
                }
                if let Some((wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl)) = wb_trig {
                    let mm = mmio.borrow();
                    composite_de_frame(uc, &mm, wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl);
                }
                st.pending_exception = Some(65); // IRQ 49 (de_acts)
                let _ = uc.emu_stop();
                return;
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().sdma2_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                // Flush any queued DE fill/writeback before SDMA2 reads the same SRAM band.
                let (fill_trig, de_trig) = {
                    let mut mm = mmio.borrow_mut();
                    (mm.de_fill_trigger.take(), mm.de_wb_trigger.take())
                };
                if let Some((dst_addr, dst_stride, size, color)) = fill_trig {
                    execute_de_fill(uc, dst_addr, dst_stride, size, color);
                }
                if let Some((wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl)) = de_trig {
                    let mm = mmio.borrow();
                    composite_de_frame(uc, &mm, wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl);
                }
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
                    // Track full 466x466 RGB565 framebuffer assembled in PSRAM from SRAM DE bands
                    // (both full-width linear copies and 2D strided partial redraws).
                    let row_bytes = 466 * 2;
                    let fb_bytes = (466 * 466 * 2) as u64;
                    if (0x3800_0000..0x3880_0000).contains(&dst_cpu)
                        && (0x2ff0_0000..0x3010_0000).contains(&src_cpu)
                        && src != 0
                        && len > 0
                    {
                        let mut mm = mmio.borrow_mut();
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
                }
                st.pending_exception = Some(55); // IRQ 39 (dma2d_lite_acts / SDMA ch2)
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
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().dma0_irq_pending.is_some() {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                let (irq, trig) = {
                    let mut mm = mmio.borrow_mut();
                    (mm.dma0_irq_pending.take(), mm.dma0_spi_trigger.take())
                };
                if let Some((src, dst, bc)) = trig {
                    let n = (bc as usize).min(4096);
                    if dst == 0x4003_0008 && n > 0 {
                        // SPI_2 TX DMA: remember register address (mask off R/W bit 0x80).
                        let mut b = [0u8; 1];
                        if uc.mem_read(dma_to_cpu_addr(src), &mut b).is_ok() {
                            mmio.borrow_mut().spi2_reg = b[0] & 0x7f;
                        }
                    } else if src == 0x4003_000c && n > 0 {
                        // SPI_2 RX DMA: return virtual LIS2DH12 register bytes (WHO_AM_I=0x33, Z_H=+1g).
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
                        st.pending_exception = Some(16 + irq_num);
                        let _ = uc.emu_stop();
                        return;
                    }
                }
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().i2c0_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().i2c0_irq_pending = false;
                if (mmio.borrow().nvic_iser0 & (1 << 18)) != 0 {
                    st.pending_exception = Some(34); // IRQ 18 (I2C_0)
                    let _ = uc.emu_stop();
                    return;
                }
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().i2c1_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().i2c1_irq_pending = false;
                if (mmio.borrow().nvic_iser0 & (1 << 19)) != 0 {
                    st.pending_exception = Some(35); // IRQ 19 (I2C_1)
                    let _ = uc.emu_stop();
                    return;
                }
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().gpio_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().gpio_irq_pending = false;
                if (mmio.borrow().nvic_iser1 & (1 << (37 - 32))) != 0 {
                    st.pending_exception = Some(53); // IRQ 37 (gpio_acts_isr)
                    let _ = uc.emu_stop();
                    return;
                }
            }
        }
        if !st.in_handler && !in_it_block(uc) && mmio.borrow().btc_irq_pending {
            let ctrl = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0);
            let primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0);
            let basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0);
            if (ctrl & 2) != 0 && primask == 0 && basepri == 0 {
                mmio.borrow_mut().btc_irq_pending = false;
                let iser1 = mmio.borrow().nvic_iser1;
                // BTC->enable (0x1012_9f80) enables IRQ 56 (0x38, exc 72); 0x1012_9a9a also registers IRQ 50 (0x32, exc 66).
                if (iser1 & (1 << (56 - 32))) != 0 {
                    st.pending_exception = Some(72); // IRQ 56 (BTC mailbox)
                    let _ = uc.emu_stop();
                    return;
                } else if (iser1 & (1 << (50 - 32))) != 0 {
                    st.pending_exception = Some(66); // IRQ 50 (BTC mailbox)
                    let _ = uc.emu_stop();
                    return;
                }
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

pub(super) fn attach_intr_hook(uc: &mut Unicorn<'static, ()>, state: Rc<RefCell<HookState>>) -> Result<()> {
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

