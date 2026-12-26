use crate::ota::FLASH_BASE;

/// Signature-resolved firmware hook addresses for unmodified Actions ATS3085S images.
///
/// Every entry is `Option` so loading a different firmware revision never jumps into
/// stale `v1.0.6` addresses mid-instruction.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct FirmwareProfile {
    /// `bl` skipping the secondary BT CPU IPC semaphore wait (`bt_drv`), resuming at `+5` Thumb.
    pub bt_ipc_sem_wait: Option<u64>,
    /// `receive_msg` call site inside `main()`'s event loop; resume target at `+0x13` Thumb.
    pub main_recv_msg: Option<u64>,
    /// `is_device_bound()` call site in `binding_view_init` and the derived `bindinfo` state byte.
    pub bind_is_bound_call: Option<u64>,
    pub bind_state_addr: Option<u64>,
    /// Return site of `_res_file_check()` (fallback when no real SPI NOR dump is mounted).
    pub res_file_check_ret: Option<u64>,
    /// Derived `tpkey` 5-slot touch ring buffer base (`0x3801_f9d8` on v1.0.6).
    pub tp_queue_addr: Option<u64>,
    /// Derived LVGL `last_tp` 20-byte `lv_indev_data_t` state (`0x3800_a388` on v1.0.6).
    pub lv_touch_state_addr: Option<u64>,
    /// Derived `lv_touch_rb` ring buffer read by `lv_touch_read_cb` (`0x3800_4268` on v1.0.6).
    pub lv_touch_rb_addr: Option<u64>,
    /// `rbuf_put(rb, data, len)` (`0x100e_d4c0` on v1.0.6).
    pub rbuf_put_addr: Option<u64>,
    /// LVGL `task_handler` (`lv_indev_read_all + lv_timer_handler`, `0x1008_1030` on v1.0.6).
    pub lvgl_task_handler_addr: Option<u64>,
    /// Derived LVGL crown encoder ring buffer base (`0x3800_18e8` on v1.0.6).
    pub lv_crown_rb_addr: Option<u64>,
    /// Hook inside `surface_get_draw_buf` (`0x1008_4716` on v1.0.6) right after `r0 = buf_ptr`.
    pub surface_get_draw_buf_hook: Option<u64>,
    /// `view_cache_set_focus_view(u16 view_id)` (`0x100e_fd5c` on v1.0.6).
    #[cfg_attr(not(test), allow(dead_code))]
    pub view_cache_set_focus_view_addr: Option<u64>,
    /// Derived `g_view_cache` struct address (`0x3800_9928` on v1.0.6).
    pub g_view_cache_addr: Option<u64>,
    /// `plate_dial_tick(plate_dial_ctx *ctx, int delta_ms)` (`0x100d_9188` on v1.0.6).
    pub plate_dial_tick_addr: Option<u64>,
    /// Hook capturing active `plate_dial_ctx` in `r6` (`0x1015_c9e4` on v1.0.6).
    pub plate_dial_ctx_hook: Option<u64>,
    /// Derived pointer to the firmware's RTC cache struct holder (`0x3800_7dc0` on v1.0.6;
    /// actual `rtc_time_t*` lives at `*(addr + 0x1c)`).
    pub rtc_cache_holder_addr: Option<u64>,
    /// `ui_service` display vsync callback (`0x1007_da10` on v1.0.6): steps `view_cache`
    /// animations (`0x101a_4eb8`), drains `tp_queue` through the gesture manager into
    /// `lv_touch_rb` (`0x1012_9654`), and posts composite frame updates (`0x101a_3bb0`).
    pub ui_vsync_cb_addr: Option<u64>,
    /// `binding_view` event callback (`0x1008_e9f8` on v1.0.6): `r0 = 1` triggers
    /// `binding_go_success()` (`0x100a_9d38`), pushing `bind_result_view` (`0x4f` / 79).
    pub bind_event_cb_addr: Option<u64>,
    /// `ble_is_connected()` (`0x100f_4fbc` on v1.0.6), overridden to `1` after `simulate_pair()`.
    pub ble_is_connected_addr: Option<u64>,
    /// `bind_result_done()` (`0x1009_8d28` on v1.0.6): exits `bind_result_view` ("Well Done")
    /// and launches `launcher` (`dial_ui`, view 59).
    pub bind_result_done_addr: Option<u64>,
    /// `z_impl_k_thread_priority_set()` (`0x100f_05d4` on v1.0.6): guarded during
    /// `call_thumb_fn` on the idle thread so restoring prio 15 doesn't trigger Zephyr assert.
    pub k_thread_priority_set_addr: Option<u64>,
    /// `go_home_view_59()` (`0x100f_4510` on v1.0.6): returns to `dial_ui` (view 59).
    pub go_home_addr: Option<u64>,
    /// `open_app_list()` (`0x100d_2100` on v1.0.6): opens `apps_view` (`0x86`) or
    /// `apps_waterfall_view` (`0xd0`) with the real presenter (`0x101b_4c44`) based on user setting.
    pub open_app_list_addr: Option<u64>,
    /// `open_sport_list()` (`0x100e_0f48` on v1.0.6): opens `sport_list_view` (Workouts, view `0x58` / 88).
    pub open_workouts_addr: Option<u64>,
    /// `gui_thread_check` `cmp r1, r5; beq +0x10` (`0x100a_4682` on v1.0.6): skips the
    /// false-positive `"%s called in thread 0x%x"` warning during synchronous `call_thumb_fn`.
    pub gui_thread_check_addr: Option<u64>,
    /// Firmware software `LZ4_decompress_safe(src, dst, src_len, dst_cap)` (`0x1007_75c0` on v1.0.6):
    /// accelerated by our native Rust `lz4_decompress_block` (hot path during watchface/UI rendering).
    pub sw_lz4_addr: Option<u64>,
    /// Firmware unaligned `memcpy` hot loop (`0x1009_1a64` on v1.0.6, returns `dst + len` in `r0`):
    /// accelerated by native `mem_read`/`mem_write` (non-overlapping ranges).
    pub sw_memcpy_addr: Option<u64>,
    /// Lifted pure-Rust LVGL style lookup routines (v1.0.6 static recompilation PoC):
    /// `lv_obj_get_style_prop` (`0x100f_3174`), `lv_style_get_prop` (`0x100e_f732`),
    /// `lv_style_get_prop_flags` (`0x1006_5614`), `lv_style_prop_get_default` (`0x100d_c3b0`).
    pub lv_obj_get_style_prop_addr: Option<u64>,
    pub lv_style_get_prop_addr: Option<u64>,
    pub lv_style_get_prop_flags_addr: Option<u64>,
    pub lv_style_prop_get_default_addr: Option<u64>,
}

fn find_unique(xip: &[u8], pattern: &[u8]) -> Option<usize> {
    let mut found = None;
    let mut offset = 0;
    while offset + pattern.len() <= xip.len() {
        if let Some(pos) = xip[offset..].windows(pattern.len()).position(|w| w == pattern) {
            let abs = offset + pos;
            if found.is_some() {
                return None; // Ambiguous signature; refuse to hook.
            }
            found = Some(abs);
            offset = abs + 1;
        } else {
            break;
        }
    }
    found
}

fn decode_thumb_bl_target(xip: &[u8], off: usize) -> Option<usize> {
    if off + 4 > xip.len() {
        return None;
    }
    let hw1 = u16::from_le_bytes([xip[off], xip[off + 1]]) as u32;
    let hw2 = u16::from_le_bytes([xip[off + 2], xip[off + 3]]) as u32;
    if (hw1 & 0xf800) != 0xf000 || (hw2 & 0xd000) != 0xd000 {
        return None;
    }
    let s = (hw1 >> 10) & 1;
    let imm10 = hw1 & 0x3ff;
    let j1 = (hw2 >> 13) & 1;
    let j2 = (hw2 >> 11) & 1;
    let imm11 = hw2 & 0x7ff;
    let i1 = (!(j1 ^ s)) & 1;
    let i2 = (!(j2 ^ s)) & 1;
    let mut disp = ((s << 24) | (i1 << 23) | (i2 << 22) | (imm10 << 12) | (imm11 << 1)) as i32;
    if s != 0 {
        disp -= 1 << 25;
    }
    let target = (off as isize) + 4 + (disp as isize);
    if target >= 0 && (target as usize) + 6 <= xip.len() {
        Some(target as usize)
    } else {
        None
    }
}

/// Derives `bindinfo` state byte address from `is_device_bound()`:
/// `ldr r0, [pc, #lit]; ldrb.w r0, [r0, #off]`.
fn derive_bind_state_addr(xip: &[u8], call_off: usize) -> Option<u64> {
    let fn_off = decode_thumb_bl_target(xip, call_off)?;
    let ldr_lit = u16::from_le_bytes([xip[fn_off], xip[fn_off + 1]]);
    if (ldr_lit & 0xf800) != 0x4800 {
        return None;
    }
    let lit_imm = ((ldr_lit & 0xff) as usize) * 4;
    let lit_off = ((fn_off + 4) & !3) + lit_imm;
    if lit_off + 4 > xip.len() {
        return None;
    }
    let base_ptr = u32::from_le_bytes([
        xip[lit_off],
        xip[lit_off + 1],
        xip[lit_off + 2],
        xip[lit_off + 3],
    ]) as u64;
    let hw1 = u16::from_le_bytes([xip[fn_off + 2], xip[fn_off + 3]]);
    let hw2 = u16::from_le_bytes([xip[fn_off + 4], xip[fn_off + 5]]);
    // Thumb-2 `ldrb.w r0, [r0, #imm12]`
    if hw1 != 0xf890 || (hw2 & 0xf000) != 0x0000 {
        return None;
    }
    let field_off = (hw2 & 0x0fff) as u64;
    Some(base_ptr + field_off)
}

impl FirmwareProfile {
    pub(super) fn detect(xip: &[u8]) -> Self {
        let bt_ipc_sem_wait = find_unique(
            xip,
            &[
                0x05, 0xf1, 0x0c, 0x00, 0xec, 0xf7, 0x4d, 0xfb, 0x4d, 0x48, 0x4d, 0x49, 0x40,
                0xea, 0x04, 0x20,
            ],
        )
        .map(|off| FLASH_BASE + off as u64 + 4);

        let main_recv_msg = find_unique(
            xip,
            &[
                0xed, 0xf0, 0x49, 0xfc, 0x01, 0x46, 0x20, 0x46, 0xed, 0xf0, 0x59, 0xfc, 0x00,
                0x28, 0x00, 0xf0, 0xef, 0x80, 0x9d, 0xf8, 0x0a, 0x20,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let (bind_is_bound_call, bind_state_addr) = find_unique(
            xip,
            &[
                0x0d, 0x48, 0x44, 0xf0, 0x27, 0xf8, 0x55, 0xf0, 0x79, 0xfc, 0x10, 0xb9, 0x0b,
                0x48, 0x43, 0xf0,
            ],
        )
        .map(|off| {
            let call_off = off + 6;
            (Some(FLASH_BASE + call_off as u64), derive_bind_state_addr(xip, call_off))
        })
        .unwrap_or((None, None));

        let res_file_check_ret = find_unique(
            xip,
            &[
                0xd8, 0xf8, 0x00, 0x00, 0x10, 0xb0, 0xbd, 0xe8, 0xf0, 0x87, 0x00, 0xbf, 0x2f,
                0x4e, 0x4f, 0x52,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let tp_queue_addr = find_unique(
            xip,
            &[
                0x2d, 0xe9, 0xf0, 0x4f, 0x87, 0xb0, 0xdf, 0xf8, 0x7c, 0x82, 0x0c, 0x46, 0x81,
                0x88, 0x98, 0xf8,
            ],
        )
        .and_then(|off| {
            // Decode `ldr.w r8, [pc, #imm12]` at off+6 -> literal holding `tp_queue` base.
            if off + 10 > xip.len() {
                return None;
            }
            let hw1 = u16::from_le_bytes([xip[off + 6], xip[off + 7]]);
            let hw2 = u16::from_le_bytes([xip[off + 8], xip[off + 9]]);
            if hw1 != 0xf8df || (hw2 & 0xf000) != 0x8000 {
                return None;
            }
            let imm = (hw2 & 0x0fff) as usize;
            let lit_off = ((off + 10) & !3) + imm;
            if lit_off + 4 > xip.len() {
                return None;
            }
            Some(u32::from_le_bytes([
                xip[lit_off],
                xip[lit_off + 1],
                xip[lit_off + 2],
                xip[lit_off + 3],
            ]) as u64)
        });

        let decode_mov = |i: usize| -> Option<u32> {
            let hw1 = u16::from_le_bytes([xip[i], xip[i + 1]]) as u32;
            let hw2 = u16::from_le_bytes([xip[i + 2], xip[i + 3]]) as u32;
            let imm4 = hw1 & 0xf;
            let i_bit = (hw1 >> 10) & 1;
            let imm3 = (hw2 >> 12) & 0x7;
            let imm8 = hw2 & 0xff;
            Some((imm4 << 12) | (i_bit << 11) | (imm3 << 8) | imm8)
        };
        let lv_touch_cb_off = find_unique(
            xip,
            &[
                0xf0, 0xb5, 0x85, 0xb0, 0x44, 0xf2, 0x68, 0x27, 0xc3, 0xf6, 0x00, 0x07, 0x0c,
                0x46, 0x69, 0x46, 0x38, 0x46, 0x14, 0x22, 0xea, 0xf0, 0xc6, 0xfb, 0x14, 0x28,
                0x4a, 0xf2, 0x88, 0x30, 0xc3, 0xf6,
            ],
        );
        let lv_touch_rb_addr = lv_touch_cb_off.and_then(|off| {
            // Decode `movw r7, #lo; movt r7, #hi` at off+4..off+12.
            if off + 12 > xip.len() {
                return None;
            }
            let lo = decode_mov(off + 4)?;
            let hi = decode_mov(off + 8)?;
            Some(((hi << 16) | lo) as u64)
        });
        let lv_touch_state_addr = lv_touch_cb_off.and_then(|off| {
            // Decode `movw r0, #lo; movt r0, #hi` at off+26..off+34.
            if off + 34 > xip.len() {
                return None;
            }
            let lo = decode_mov(off + 26)?;
            let hi = decode_mov(off + 30)?;
            Some(((hi << 16) | lo) as u64)
        });
        let rbuf_put_addr = find_unique(
            xip,
            &[
                0xf8, 0xb5, 0x14, 0x46, 0x0e, 0x46, 0xd0, 0xe9, 0x00, 0x12, 0x05, 0x46, 0x80,
                0x68, 0x82, 0x1a, 0x11, 0x44, 0xa1, 0x42, 0x01, 0xd2, 0x00, 0x24,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let lvgl_task_handler_addr = find_unique(
            xip,
            &[
                0x10, 0xb5, 0x00, 0x20, 0x68, 0xf0, 0xf0, 0xff, 0x60, 0xb1, 0x04, 0x46, 0x20,
                0x68, 0x40, 0x69, 0x00, 0x28, 0x18, 0xbf, 0xa2, 0xf7, 0xb4, 0xfa,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let lv_crown_rb_addr = find_unique(
            xip,
            &[
                0xb0, 0xb5, 0x0e, 0x4b, 0xd3, 0xe9, 0x00, 0x20, 0x82, 0x42, 0x03, 0xd1, 0x00,
                0x23, 0x00, 0x20, 0x00, 0x22, 0x0e, 0xe0, 0x9a, 0x68, 0x10, 0x40,
            ],
        )
        .and_then(|off| {
            // Decode `ldr r3, [pc, #imm]` at off+2 -> literal holding `lv_crown_rb` base.
            if off + 4 > xip.len() {
                return None;
            }
            let hw = u16::from_le_bytes([xip[off + 2], xip[off + 3]]);
            if (hw & 0xf800) != 0x4800 {
                return None;
            }
            let lit_off = ((off + 6) & !3) + ((hw & 0xff) as usize) * 4;
            if lit_off + 4 > xip.len() {
                return None;
            }
            Some(u32::from_le_bytes([
                xip[lit_off],
                xip[lit_off + 1],
                xip[lit_off + 2],
                xip[lit_off + 3],
            ]) as u64)
        });

        let surface_get_draw_buf_hook = find_unique(
            xip,
            &[
                0x2d, 0xe9, 0xf0, 0x41, 0x04, 0x46, 0x00, 0x7d, 0x70, 0xb1, 0x90, 0x46, 0x0e,
                0x46, 0xc8, 0x07, 0x1a, 0xd1, 0x60, 0x7d, 0x84, 0xf8, 0x30, 0x60,
            ],
        )
        .map(|off| FLASH_BASE + off as u64 + 0x1e);

        let view_cache_focus_off = find_unique(
            xip,
            &[
                0x70, 0xb5, 0x04, 0x46, 0x20, 0x48, 0x21, 0x49, 0x22, 0x46, 0x08, 0x1a, 0x20,
                0x49, 0xc0, 0xf3, 0xc7, 0x00, 0x41, 0xea, 0x00, 0x20, 0x1f, 0xa1,
            ],
        );
        let view_cache_set_focus_view_addr = view_cache_focus_off.map(|off| FLASH_BASE + off as u64);
        let g_view_cache_addr = view_cache_focus_off.and_then(|off| {
            // Decode `ldr r6, [pc, #imm]` at off+0x26 -> literal holding `g_view_cache` base.
            if off + 0x28 > xip.len() {
                return None;
            }
            let hw = u16::from_le_bytes([xip[off + 0x26], xip[off + 0x27]]);
            if (hw & 0xf800) != 0x4800 {
                return None;
            }
            let lit_off = ((off + 0x2a) & !3) + ((hw & 0xff) as usize) * 4;
            if lit_off + 4 > xip.len() {
                return None;
            }
            Some(u32::from_le_bytes([
                xip[lit_off],
                xip[lit_off + 1],
                xip[lit_off + 2],
                xip[lit_off + 3],
            ]) as u64)
        });

        let plate_dial_tick_addr = find_unique(
            xip,
            &[
                0xf8, 0xb5, 0x05, 0x46, 0xd0, 0xf8, 0x78, 0x06, 0x0c, 0x46, 0x01, 0x68, 0x11,
                0xb1, 0x05, 0xf2, 0x7c, 0x60, 0x88, 0x47, 0x05, 0xf1, 0xd8, 0x06,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let plate_dial_ctx_hook = find_unique(
            xip,
            &[
                0xd6, 0xf8, 0x78, 0x06, 0x01, 0x68, 0x11, 0xb1, 0x06, 0xf2, 0x7c, 0x60, 0x88,
                0x47, 0x21, 0x68, 0x20, 0x46, 0x88, 0x47,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let rtc_cache_holder_addr = find_unique(
            xip,
            &[
                0x10, 0xb5, 0x05, 0x49, 0xc9, 0x69, 0x0a, 0x68, 0x4b, 0x68, 0x8c, 0x68, 0xc9,
                0x68, 0x02, 0x60, 0x43, 0x60, 0x84, 0x60, 0xc1, 0x60, 0x10, 0xbd,
            ],
        )
        .and_then(|off| {
            let hw = u16::from_le_bytes([xip[off + 2], xip[off + 3]]);
            if (hw & 0xf800) != 0x4800 {
                return None;
            }
            let lit_off = ((off + 6) & !3) + ((hw & 0xff) as usize) * 4;
            if lit_off + 4 > xip.len() {
                return None;
            }
            Some(u32::from_le_bytes([
                xip[lit_off],
                xip[lit_off + 1],
                xip[lit_off + 2],
                xip[lit_off + 3],
            ]) as u64)
        });

        let ui_vsync_cb_addr = find_unique(
            xip,
            &[
                0xb0, 0xb5, 0x86, 0xb0, 0x26, 0xf1, 0x12, 0xfd, 0x04, 0x46, 0x27, 0xf1, 0x4d,
                0xfa, 0xab, 0xf0, 0x19, 0xfe, 0x49, 0xf6, 0x44, 0x15, 0xc3, 0xf6,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let bind_event_cb_addr = find_unique(
            xip,
            &[
                0x01, 0x28, 0x08, 0xbf, 0x1b, 0xf0, 0x9c, 0xb9, 0x03, 0x28, 0x18, 0xbf, 0x70,
                0x47, 0x80, 0xb5, 0x67, 0xf0, 0xf2, 0xfc, 0x9a, 0x28, 0x04, 0xd1, 0x67, 0xf0,
                0xee, 0xfc,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let ble_is_connected_addr = find_unique(
            xip,
            &[
                0x02, 0x48, 0x80, 0x6b, 0x00, 0xb1, 0x00, 0x47, 0x00, 0x20, 0x70, 0x47,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let bind_result_done_addr = find_unique(
            xip,
            &[
                0x80, 0xb5, 0x57, 0xf0, 0x4b, 0xff, 0x31, 0xf0, 0x96, 0xff, 0x10, 0xb1, 0x59,
                0xf0, 0x40, 0xff, 0x01, 0xe0, 0x5b, 0xf0, 0xe9, 0xfb, 0x00, 0x20,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let k_thread_priority_set_addr = find_unique(
            xip,
            &[
                0xb0, 0xb5, 0x05, 0x46, 0x01, 0xf1, 0x10, 0x00, 0x0c, 0x46, 0x1f, 0x28, 0x0c,
                0xd3, 0x0f, 0x48, 0x0f, 0x49, 0x07, 0xf0, 0xc8, 0xff, 0x0f, 0xa0,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let go_home_addr = find_unique(
            xip,
            &[
                0x70, 0xb5, 0x19, 0x48, 0x3b, 0x21, 0x01, 0x80, 0x18, 0x48, 0x42, 0x68, 0x12,
                0xb1, 0x17, 0x48, 0x01, 0x21, 0x90, 0x47,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let open_app_list_addr = find_unique(
            xip,
            &[
                0xbf, 0xff, 0x1e, 0xf0, 0x5d, 0xfd, 0xed, 0xf7, 0x69, 0xff, 0x04, 0x46, 0x07,
                0x48, 0x42, 0x68, 0x12, 0xb1, 0x06, 0x48, 0x00, 0x21, 0x90, 0x47, 0x05, 0x49,
                0x86, 0x20, 0x00, 0x2c, 0x08, 0xbf, 0xd0, 0x20, 0xfc, 0xf7,
            ],
        )
        .map(|off| FLASH_BASE + off as u64 - 4);

        let open_workouts_addr = find_unique(
            xip,
            &[
                0x80, 0xb5, 0x01, 0x20, 0x03, 0xf0, 0x70, 0xfd, 0x02, 0x49, 0x58, 0x20, 0xbd,
                0xe8, 0x80, 0x40, 0x14, 0xf0, 0x47, 0xbe,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let gui_thread_check_addr = find_unique(
            xip,
            &[
                0x01, 0x68, 0x41, 0xb1, 0xa9, 0x42, 0x07, 0xd0, 0x05, 0xa0, 0x21, 0x46, 0x2a,
                0x46, 0xbd, 0xe8, 0xb0, 0x40,
            ],
        )
        .map(|off| FLASH_BASE + off as u64 + 4);

        let sw_lz4_addr = find_unique(
            xip,
            &[
                0x2d, 0xe9, 0xf0, 0x4f, 0x89, 0xb0, 0x00, 0x28, 0x00, 0xf0, 0x30, 0x81, 0x00,
                0x2b, 0x00, 0xf0, 0x25, 0x81, 0x00, 0x2a, 0x00, 0xf0, 0x2a, 0x81, 0x0b, 0x44,
                0x02, 0x44,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let sw_memcpy_addr = find_unique(
            xip,
            &[
                0x03, 0x2a, 0x40, 0xf2, 0x30, 0x80, 0x10, 0xf0, 0x03, 0x0c, 0x00, 0xf0, 0x15,
                0x80, 0x11, 0xf8, 0x01, 0x3b, 0xbc, 0xf1, 0x02, 0x0f, 0x62, 0x44, 0x98, 0xbf,
                0x11, 0xf8,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let lv_obj_get_style_prop_addr = find_unique(
            xip,
            &[
                0x2d, 0xe9, 0xf0, 0x4f, 0x85, 0xb0, 0x0f, 0x46, 0x05, 0x46, 0x10, 0x46, 0x01,
                0x21, 0x14, 0x46, 0x6c, 0xf7, 0x87, 0xf8, 0x02, 0x90, 0xcd, 0xe9,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let lv_style_get_prop_addr = find_unique(
            xip,
            &[
                0xf8, 0xb5, 0x14, 0x46, 0x02, 0x46, 0xc0, 0x79, 0x4f, 0xf6, 0xff, 0x75, 0x93,
                0x88, 0xab, 0x42, 0x0c, 0xd0, 0xe8, 0xb3, 0x01, 0x28, 0x16, 0xd1,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let lv_style_get_prop_flags_addr = find_unique(
            xip,
            &[
                0x4f, 0xf6, 0xff, 0x71, 0x88, 0x42, 0x04, 0xbf, 0x1f, 0x20, 0x70, 0x47, 0x08,
                0xb9, 0x00, 0x20, 0x70, 0x47, 0x70, 0x28, 0x01, 0xd8, 0x09, 0x49,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        let lv_style_prop_get_default_addr = find_unique(
            xip,
            &[
                0xa0, 0xf1, 0x30, 0x01, 0x27, 0x29, 0x17, 0xd8, 0xdf, 0xe8, 0x01, 0xf0, 0x14,
                0x2d, 0x14, 0x35, 0x14, 0x14, 0x14, 0x2d, 0x14, 0x14, 0x14, 0x14,
            ],
        )
        .map(|off| FLASH_BASE + off as u64);

        Self {
            bt_ipc_sem_wait,
            main_recv_msg,
            bind_is_bound_call,
            bind_state_addr,
            res_file_check_ret,
            tp_queue_addr,
            lv_touch_state_addr,
            lv_touch_rb_addr,
            rbuf_put_addr,
            lvgl_task_handler_addr,
            lv_crown_rb_addr,
            surface_get_draw_buf_hook,
            view_cache_set_focus_view_addr,
            g_view_cache_addr,
            plate_dial_tick_addr,
            plate_dial_ctx_hook,
            rtc_cache_holder_addr,
            ui_vsync_cb_addr,
            bind_event_cb_addr,
            ble_is_connected_addr,
            bind_result_done_addr,
            k_thread_priority_set_addr,
            go_home_addr,
            open_app_list_addr,
            open_workouts_addr,
            gui_thread_check_addr,
            sw_lz4_addr,
            sw_memcpy_addr,
            lv_obj_get_style_prop_addr,
            lv_style_get_prop_addr,
            lv_style_get_prop_flags_addr,
            lv_style_prop_get_default_addr,
        }
    }
}
