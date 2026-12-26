use super::bus::SharedBus;

/// Pure-Rust static recompilation of unmodified `v1.0.6` hot LVGL style-lookup routines,
/// operating directly on the zero-copy `SharedBus` (SRAM / PSRAM / Flash / NOR).
///
/// Lifted functions (signature-resolved in `FirmwareProfile::detect`, differentially verified
/// against Unicorn Cortex-M4F in `cpu::tests`):
/// - `0x1006_5614`: `lv_style_get_prop_flags(prop)`
/// - `0x100d_c3b0`: `lv_style_prop_get_default(prop)`
/// - `0x100e_f732`: `lv_style_get_prop(style, prop, out_val)`
/// - `0x100f_3174`: `lv_obj_get_style_prop(obj, part, prop)`

const PROP_FLAGS_FLASH_ADDR: u64 = 0x101a_fb8e;
const CUSTOM_PROP_FLAGS_PTR_ADDR: u64 = 0x3800_9250;
const CUSTOM_PROP_COUNT_ADDR: u64 = 0x3800_a384;
const DEFAULT_FONT_ADDR: u32 = 0x101b_e820;

#[inline]
fn read_u8(bus: &SharedBus, addr: u64) -> Option<u8> {
    let mut b = [0u8; 1];
    bus.mem_read(addr, &mut b).then_some(b[0])
}

#[inline]
fn read_u16(bus: &SharedBus, addr: u64) -> Option<u16> {
    let mut b = [0u8; 2];
    bus.mem_read(addr, &mut b).then_some(u16::from_le_bytes(b))
}

#[inline]
fn read_u32(bus: &SharedBus, addr: u64) -> Option<u32> {
    let mut b = [0u8; 4];
    bus.mem_read(addr, &mut b).then_some(u32::from_le_bytes(b))
}

#[inline]
fn write_u32(bus: &SharedBus, addr: u64, val: u32) -> bool {
    bus.mem_write(addr, &val.to_le_bytes())
}

/// Lifted `0x1006_5614`: `_lv_style_get_prop_flags(u32 prop) -> u8`.
#[inline]
pub(super) fn lv_style_get_prop_flags(bus: &SharedBus, prop: u32) -> Option<u8> {
    if prop == 0xffff {
        return Some(0x1f);
    }
    if prop == 0 {
        return Some(0);
    }
    if prop <= 0x70 {
        return read_u8(bus, PROP_FLAGS_FLASH_ADDR + prop as u64);
    }
    let table_ptr = read_u32(bus, CUSTOM_PROP_FLAGS_PTR_ADDR)?;
    if table_ptr == 0 {
        return Some(0);
    }
    let idx = prop.wrapping_sub(0x71) & 0xffff;
    let count = read_u32(bus, CUSTOM_PROP_COUNT_ADDR)?;
    if count <= idx {
        return Some(0);
    }
    read_u8(bus, table_ptr as u64 + idx as u64)
}

/// Lifted `0x100d_c3b0`: `lv_style_prop_get_default(u32 prop) -> u32`.
#[inline]
pub(super) fn lv_style_prop_get_default(prop: u32) -> u32 {
    match prop {
        0x03 | 0x06 => 0x1fff_ffff,
        0x20 => 0x0000_ffff,
        0x25 | 0x29 | 0x31 | 0x37 | 0x45 | 0x46 | 0x4e | 0x53 | 0x56 | 0x60 | 0x61 => 0xff,
        0x33 => 0x0f,
        0x57 => DEFAULT_FONT_ADDR,
        0x6d => 0x100,
        _ => 0,
    }
}

/// Lifted `0x100e_f732`: `lv_style_get_prop_inlined(style, prop, out_val) -> 0|1|2`.
#[inline]
pub(super) fn lv_style_get_prop(
    bus: &SharedBus,
    style: u32,
    prop: u32,
    out_val: Option<u32>,
) -> Option<(u32, Option<u32>)> {
    if style == 0 {
        return None;
    }
    let prop_cnt = read_u8(bus, style as u64 + 7)? as u32;
    let prop1 = read_u16(bus, style as u64 + 4)? as u32;
    let found_val = if prop1 == 0xffff {
        // Multi-property array: `values_and_props` at `*(style)`, stride 8 bytes (`u16 prop, pad, u32 val`).
        let base = read_u32(bus, style as u64)?;
        let mut matched: Option<(u32, u32)> = None;
        for i in 0..prop_cnt {
            let p_raw = read_u16(bus, base as u64 + (i as u64) * 8)? as u32;
            if (p_raw & 0x3fff) == prop {
                matched = Some((i, p_raw));
                break;
            }
        }
        let Some((i, p_raw)) = matched else {
            return Some((0, None));
        };
        if (p_raw & 0x8000) != 0 {
            return Some((2, None));
        }
        if (p_raw & 0x4000) != 0 {
            lv_style_prop_get_default(prop)
        } else {
            read_u32(bus, base as u64 + (i as u64) * 8 + 4)?
        }
    } else if prop_cnt == 0 {
        return Some((0, None));
    } else if prop_cnt == 1 {
        // Single-property inline style: `v_p.value1` at `style + 0`.
        if (prop1 & 0x3fff) != prop {
            return Some((0, None));
        }
        if (prop1 & 0x8000) != 0 {
            return Some((2, None));
        }
        if (prop1 & 0x4000) != 0 {
            lv_style_prop_get_default(prop)
        } else {
            read_u32(bus, style as u64)?
        }
    } else {
        // Packed array: `prop_cnt` values at `base`, followed by `prop_cnt` `u16` props at `base + 4*prop_cnt`.
        let base = read_u32(bus, style as u64)?;
        let props_base = base as u64 + (prop_cnt as u64) * 4;
        let mut matched: Option<(u32, u32)> = None;
        for i in 0..prop_cnt {
            let p_raw = read_u16(bus, props_base + (i as u64) * 2)? as u32;
            if (p_raw & 0x3fff) == prop {
                matched = Some((i, p_raw));
                break;
            }
        }
        let Some((i, p_raw)) = matched else {
            return Some((0, None));
        };
        if (p_raw & 0x8000) != 0 {
            return Some((2, None));
        }
        if (p_raw & 0x4000) != 0 {
            lv_style_prop_get_default(prop)
        } else {
            read_u32(bus, base as u64 + (i as u64) * 4)?
        }
    };
    if let Some(dst) = out_val {
        if dst != 0 && !write_u32(bus, dst as u64, found_val) {
            return None;
        }
    }
    Some((1, Some(found_val)))
}

/// Lifted `0x100f_3174`: `lv_obj_get_style_prop(obj, part, prop) -> u32`.
///
/// Matches the exact `v1.0.6` inheritance, local-style, state-specificity, `INHERIT` (2),
/// parent traversal, and `width`/`height` fallback logic at `0x100f_3174`–`0x100f_32b2`.
pub(super) fn lv_obj_get_style_prop(
    bus: &SharedBus,
    mut obj: u32,
    mut part: u32,
    prop: u32,
) -> Option<u32> {
    let orig_obj = obj;
    let orig_part = part;
    let inherit = (lv_style_get_prop_flags(bus, prop)? & 1) != 0;

    // Group index matching `0x1005_8d9c`: min((prop >> 4) & 0x1f, 7).
    let group_idx = ((prop >> 4) & 0x1f).min(7);
    let group_mask = 1u32 << group_idx;

    // Outer inheritance loop (re-enters at 0x100f_318e).
    for _depth in 0..128 {
        if obj == 0 {
            break;
        }
        let state = read_u16(bus, obj as u64 + 0x28)? as u32;
        let state_inv = state ^ 0xffff;
        let flags_2a = read_u16(bus, obj as u64 + 0x2a)? as u32;
        let style_cnt = (flags_2a >> 4) & 0x3f;
        let skip_trans = (flags_2a & 8) != 0;
        let styles_ptr = read_u32(bus, obj as u64 + 0x0c)?;

        // Phase 1: check transition styles first (when `skip_trans == 0`).
        let mut idx = 0u32;
        let mut found_res = 0u32;
        let mut out_val = 0u32;
        while idx < style_cnt {
            let entry_addr = styles_ptr as u64 + (idx as u64) * 8;
            let sel = read_u32(bus, entry_addr + 4)?;
            let is_trans = (sel & 0x0200_0000) != 0;
            if skip_trans || !is_trans {
                if !is_trans {
                    break;
                }
                idx += 1;
                continue;
            }
            if (sel & 0x00ff_0000) == part {
                let style_ptr = read_u32(bus, entry_addr)?;
                let has_group = read_u8(bus, style_ptr as u64 + 6)? as u32;
                if (has_group & group_mask) != 0 {
                    let (res, val_opt) = lv_style_get_prop(bus, style_ptr, prop, None)?;
                    if res == 1 {
                        return Some(val_opt.unwrap_or(0));
                    }
                    if res == 2 {
                        found_res = 2;
                        break;
                    }
                }
            }
            idx += 1;
        }

        // Phase 2: check regular styles sorted by highest matching state weight.
        if found_res != 2 {
            let mut weight = -1i32;
            while idx < style_cnt {
                let entry_addr = styles_ptr as u64 + (idx as u64) * 8;
                let style_ptr = read_u32(bus, entry_addr)?;
                let has_group = read_u8(bus, style_ptr as u64 + 6)? as u32;
                if (has_group & group_mask) != 0 {
                    let sel = read_u32(bus, entry_addr + 4)?;
                    if (sel & 0x00ff_0000) == part {
                        let s_state = (sel & 0xffff) as i32;
                        if s_state > weight && (s_state as u32 & state_inv) == 0 {
                            let (res, val_opt) = lv_style_get_prop(bus, style_ptr, prop, None)?;
                            if res == 1 {
                                weight = s_state;
                                out_val = val_opt.unwrap_or(0);
                                if (state as i32) == s_state {
                                    return Some(out_val);
                                }
                            } else if res == 2 {
                                found_res = 2;
                                break;
                            }
                        }
                    }
                }
                idx += 1;
            }
            if found_res != 2 && weight >= 0 {
                return Some(out_val);
            }
        }

        // Not found (0) or explicit LV_STYLE_PROP_INV (2): inherit or break to default.
        if !inherit {
            break;
        }
        if part != 0 && found_res != 2 {
            part = 0;
        } else {
            obj = read_u32(bus, obj as u64 + 4)?; // lv_obj_get_parent(obj)
        }
    }

    // Default / class fallback (`0x100f_327e`–`0x100f_32b2`).
    if orig_part == 0 && (prop == 1 || prop == 4) {
        let mut class_p = orig_obj;
        while class_p != 0 {
            let class_ptr = read_u32(bus, class_p as u64)?;
            if class_ptr == 0 {
                return Some(0);
            }
            let off = if prop == 1 { 0x14u64 } else { 0x18u64 };
            let val = read_u32(bus, class_ptr as u64 + off)?;
            if val != 0 {
                return Some(val);
            }
            class_p = class_ptr;
        }
        return Some(0);
    }
    Some(lv_style_prop_get_default(prop))
}
