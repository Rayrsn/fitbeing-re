use crate::flash::NorFlashImage;
use anyhow::{anyhow, Result};
use unicorn_engine::unicorn_const::Prot;
use unicorn_engine::{RegisterARM, Unicorn};

pub const ROM_BASE: u64 = 0x0000_0000;
pub const ROM_SIZE: u64 = 64 * 1024;
pub const ROM_TABLE_BASE: u64 = 0x0000_7000;
pub const ROM_TABLE_ENTRIES: usize = 256;
pub const ROM_STUB_BASE: u64 = 0x0000_8000;
pub const ROM_STUB_END: u64 = ROM_STUB_BASE + (ROM_TABLE_ENTRIES as u64) * 4;

pub const SPINOR_API_PTR_ADDR: u64 = 0x0000_01a4;
pub const SPINOR_TABLE_BASE: u64 = 0x0000_7800;
pub const SPINOR_TABLE_ENTRIES: usize = 64;
pub const SPINOR_STUB_BASE: u64 = 0x0000_8800;
pub const SPINOR_STUB_END: u64 = SPINOR_STUB_BASE + (SPINOR_TABLE_ENTRIES as u64) * 4;

const MAX_MEMSET_LEN: usize = 2 * 1024 * 1024;

/// Maps a virtual ATS3085S Mask ROM at `0x0000_0000..0x0001_0000`.
///
/// Populates 128 function pointers at `0x0000_7000` pointing to 4-byte Thumb-2
/// `bx lr; nop` trampolines at `0x0000_8000 + idx * 4`.
pub fn install_virtual_rom(uc: &mut Unicorn<'static, ()>) -> Result<()> {
    // Note: Prot::ALL allows harmless NULL writes (e.g. `str r3, [0x0]` in platform_flash_init)
    uc.mem_map(ROM_BASE, ROM_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map Mask ROM failed: {e:?}"))?;

    let mut table = Vec::with_capacity(ROM_TABLE_ENTRIES * 4);
    let mut stubs = Vec::with_capacity(ROM_TABLE_ENTRIES * 4);
    for idx in 0..ROM_TABLE_ENTRIES {
        let stub_ptr = ((ROM_STUB_BASE as u32) + (idx as u32) * 4) | 1;
        table.extend_from_slice(&stub_ptr.to_le_bytes());
        // Thumb-2: `bx lr` (0x4770), `nop` (0xbf00)
        stubs.extend_from_slice(&[0x70, 0x47, 0x00, 0xbf]);
    }

    uc.mem_write(ROM_TABLE_BASE, &table)
        .map_err(|e| anyhow!("mem_write Mask ROM pointer table failed: {e:?}"))?;
    uc.mem_write(ROM_STUB_BASE, &stubs)
        .map_err(|e| anyhow!("mem_write Mask ROM stubs failed: {e:?}"))?;

    // Populate Actions `p_spinor_api` pointer at 0x0000_01a4
    uc.mem_write(SPINOR_API_PTR_ADDR, &(SPINOR_TABLE_BASE as u32).to_le_bytes())
        .map_err(|e| anyhow!("mem_write SPINOR API ptr failed: {e:?}"))?;
    let mut sp_table = Vec::with_capacity(SPINOR_TABLE_ENTRIES * 4);
    let mut sp_stubs = Vec::with_capacity(SPINOR_TABLE_ENTRIES * 4);
    for idx in 0..SPINOR_TABLE_ENTRIES {
        let stub_ptr = ((SPINOR_STUB_BASE as u32) + (idx as u32) * 4) | 1;
        sp_table.extend_from_slice(&stub_ptr.to_le_bytes());
        sp_stubs.extend_from_slice(&[0x70, 0x47, 0x00, 0xbf]);
    }
    uc.mem_write(SPINOR_TABLE_BASE, &sp_table)
        .map_err(|e| anyhow!("mem_write SPINOR API table failed: {e:?}"))?;
    uc.mem_write(SPINOR_STUB_BASE, &sp_stubs)
        .map_err(|e| anyhow!("mem_write SPINOR stubs failed: {e:?}"))?;
    Ok(())
}

/// Reads a NUL-terminated C string from Unicorn memory up to `max_len` bytes.
fn read_c_string(uc: &Unicorn<()>, addr: u64, max_len: usize) -> String {
    if addr == 0 {
        return String::from("(null)");
    }
    let mut bytes = Vec::new();
    let mut buf = [0u8; 1];
    for i in 0..max_len {
        if uc.mem_read(addr + i as u64, &mut buf).is_err() || buf[0] == 0 {
            break;
        }
        bytes.push(buf[0]);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn read_u32_le(uc: &Unicorn<()>, addr: u64) -> u32 {
    let mut b = [0u8; 4];
    if uc.mem_read(addr, &mut b).is_ok() {
        u32::from_le_bytes(b)
    } else {
        0
    }
}

/// Minimal `cbvprintf(out, ctx, fmt, va_list)` formatter for Zephyr `printk`.
fn format_cbvprintf(uc: &Unicorn<()>, fmt_addr: u64, va_ptr: u64) -> String {
    let fmt = read_c_string(uc, fmt_addr, 256);
    let mut out = String::new();
    let mut chars = fmt.chars().peekable();
    let mut arg_idx = 0u64;

    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        if let Some(&'%') = chars.peek() {
            chars.next();
            out.push('%');
            continue;
        }

        // Skip optional flags, width, precision, and length modifiers (e.g. %08x, %lu, %.4s)
        while let Some(&c) = chars.peek() {
            if matches!(c, '-' | '+' | ' ' | '#' | '.' | 'l' | 'h' | 'z') || c.is_ascii_digit() {
                chars.next();
            } else {
                break;
            }
        }

        let spec = chars.next().unwrap_or('\0');
        let arg = read_u32_le(uc, va_ptr.wrapping_add(arg_idx * 4));
        match spec {
            'd' | 'i' => {
                arg_idx += 1;
                out.push_str(&format!("{}", arg as i32));
            }
            'u' => {
                arg_idx += 1;
                out.push_str(&format!("{arg}"));
            }
            'x' => {
                arg_idx += 1;
                out.push_str(&format!("{arg:x}"));
            }
            'X' => {
                arg_idx += 1;
                out.push_str(&format!("{arg:X}"));
            }
            'p' => {
                arg_idx += 1;
                out.push_str(&format!("0x{arg:08x}"));
            }
            's' => {
                arg_idx += 1;
                out.push_str(&read_c_string(uc, arg as u64, 128));
            }
            'c' => {
                arg_idx += 1;
                let c = (arg & 0xff) as u8;
                if c.is_ascii_graphic() || c == b' ' {
                    out.push(c as char);
                }
            }
            other => {
                out.push('%');
                if other != '\0' {
                    out.push(other);
                }
            }
        }
    }

    out.trim_end_matches(['\r', '\n']).to_string()
}

/// Raw LZ4 block decompressor matching Actions Mask ROM slot `0x0000_7090`
/// (`LZ4_decompress_safe(src, dst, src_len, dst_cap)`).
fn lz4_decompress_block(src: &[u8], dst_cap: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(dst_cap);
    let mut i = 0usize;
    while i < src.len() {
        let tok = src[i];
        i += 1;

        let mut lit_len = (tok >> 4) as usize;
        if lit_len == 15 {
            while i < src.len() {
                let b = src[i];
                i += 1;
                lit_len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        if i + lit_len > src.len() {
            return None;
        }
        let copy_lit = lit_len.min(dst_cap.saturating_sub(out.len()));
        out.extend_from_slice(&src[i..i + copy_lit]);
        i += lit_len;
        if out.len() >= dst_cap || i >= src.len() {
            break;
        }

        if i + 2 > src.len() {
            return None;
        }
        let off = (src[i] as usize) | ((src[i + 1] as usize) << 8);
        i += 2;
        if off == 0 || off > out.len() {
            return None;
        }

        let mut match_len = (tok & 0x0f) as usize + 4;
        if match_len == 19 {
            while i < src.len() {
                let b = src[i];
                i += 1;
                match_len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        for _ in 0..match_len {
            if out.len() >= dst_cap {
                break;
            }
            let b = out[out.len() - off];
            out.push(b);
        }
    }
    Some(out)
}

/// Executes a virtual Mask ROM stub when PC enters `ROM_STUB_BASE..ROM_STUB_END`.
pub fn handle_rom_stub(uc: &mut Unicorn<()>, stub_addr: u64) -> Option<String> {
    let slot_addr = ROM_TABLE_BASE + (stub_addr - ROM_STUB_BASE);
    let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
    let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
    let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
    let r3 = uc.reg_read(RegisterARM::R3).unwrap_or(0) as u32;
    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;

    match slot_addr {
        0x0000_7030 => {
            if r0 != 0 && r1 != 0 {
                let mut bytes = Vec::new();
                let mut b = [0u8; 1];
                for i in 0..4096u64 {
                    if uc.mem_read(r1 as u64 + i, &mut b).is_err() {
                        break;
                    }
                    bytes.push(b[0]);
                    if b[0] == 0 {
                        break;
                    }
                }
                if !bytes.ends_with(&[0]) {
                    bytes.push(0);
                }
                let _ = uc.mem_write(r0 as u64, &bytes);
            }
            None
        }
        0x0000_7034 | 0x0000_7070 => {
            let len = (r2 as usize).min(MAX_MEMSET_LEN);
            if len > 0 {
                if let Ok(buf) = uc.mem_read_as_vec(r1 as u64, len) {
                    let _ = uc.mem_write(r0 as u64, &buf);
                }
            }
            if slot_addr == 0x0000_7070 {
                // `0x7070` is the hot NOR-XIP memcpy path; suppress per-read spam.
                let _ = uc.reg_write(RegisterARM::R0, r0 as u64);
                None
            } else {
                Some(format!(
                    "[ROM] memcpy(dst=0x{r0:08x}, src=0x{r1:08x}, len=0x{r2:x}) lr=0x{lr:08x}"
                ))
            }
        }
        0x0000_7038 => {
            let target = (r1 & 0xff) as u8;
            let mut found = 0u64;
            let mut b = [0u8; 1];
            if r0 != 0 {
                for i in 0..1024u64 {
                    if uc.mem_read(r0 as u64 + i, &mut b).is_err() {
                        break;
                    }
                    if b[0] == target {
                        found = r0 as u64 + i;
                        break;
                    }
                    if b[0] == 0 {
                        break;
                    }
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, found);
            None
        }
        0x0000_7040 => {
            let mut len = 0u64;
            let mut b = [0u8; 1];
            if r0 != 0 {
                for i in 0..4096u64 {
                    if uc.mem_read(r0 as u64 + i, &mut b).is_err() || b[0] == 0 {
                        break;
                    }
                    len += 1;
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, len);
            None
        }
        0x0000_7048 => {
            let s1 = read_c_string(uc, r0 as u64, 256);
            let s2 = read_c_string(uc, r1 as u64, 256);
            let res: u64 = match s1.as_bytes().cmp(s2.as_bytes()) {
                std::cmp::Ordering::Less => 0xffff_ffff,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            };
            let _ = uc.reg_write(RegisterARM::R0, res);
            None
        }
        0x0000_704c => {
            let n = (r2 as usize).min(256);
            let s1 = read_c_string(uc, r0 as u64, n);
            let s2 = read_c_string(uc, r1 as u64, n);
            let res: u64 = match s1.as_bytes().cmp(s2.as_bytes()) {
                std::cmp::Ordering::Less => 0xffff_ffff,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            };
            let _ = uc.reg_write(RegisterARM::R0, res);
            None
        }
        0x0000_7054 => {
            // strcat(dst, src)
            if r0 != 0 && r1 != 0 {
                let mut dst_end = r0 as u64;
                let mut b = [0u8; 1];
                for _ in 0..4096u64 {
                    if uc.mem_read(dst_end, &mut b).is_err() || b[0] == 0 {
                        break;
                    }
                    dst_end += 1;
                }
                let mut src = Vec::new();
                for i in 0..4096u64 {
                    if uc.mem_read(r1 as u64 + i, &mut b).is_err() {
                        break;
                    }
                    src.push(b[0]);
                    if b[0] == 0 {
                        break;
                    }
                }
                if !src.ends_with(&[0]) {
                    src.push(0);
                }
                let _ = uc.mem_write(dst_end, &src);
            }
            let _ = uc.reg_write(RegisterARM::R0, r0 as u64);
            None
        }
        0x0000_7068 => {
            // memcmp(a, b, n)
            let n = (r2 as usize).min(MAX_MEMSET_LEN);
            let mut res: u64 = 0;
            if n > 0 && r0 != 0 && r1 != 0 {
                if let (Ok(a), Ok(b)) = (uc.mem_read_as_vec(r0 as u64, n), uc.mem_read_as_vec(r1 as u64, n)) {
                    for (&x, &y) in a.iter().zip(b.iter()) {
                        if x != y {
                            res = (x as i32 - y as i32) as u32 as u64;
                            break;
                        }
                    }
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, res);
            None
        }
        0x0000_7074 => {
            let val = (r1 & 0xff) as u8;
            let len = (r2 as usize).min(MAX_MEMSET_LEN);
            if len > 0 {
                let buf = vec![val; len];
                let _ = uc.mem_write(r0 as u64, &buf);
            }
            Some(format!(
                "[ROM] memset(dst=0x{r0:08x}, val=0x{:02x}, len=0x{r2:x}) lr=0x{lr:08x}",
                r1 & 0xff
            ))
        }
        0x0000_707c => {
            let msg = format_cbvprintf(uc, r2 as u64, r3 as u64);
            let _ = uc.reg_write(RegisterARM::R0, msg.len() as u64);
            Some(format!("[ZEPHYR] {msg}"))
        }
        0x0000_7090 => {
            // Actions Mask ROM LZ4_decompress_safe(src, dst, src_len, dst_cap)
            let src_len = (r2 as usize).min(MAX_MEMSET_LEN);
            let dst_cap = (r3 as usize).min(MAX_MEMSET_LEN);
            let mut written = 0u64;
            if r0 != 0 && r1 != 0 && src_len > 0 && dst_cap > 0 {
                if let Ok(src) = uc.mem_read_as_vec(r0 as u64, src_len) {
                    if let Some(dec) = lz4_decompress_block(&src, dst_cap) {
                        written = dec.len() as u64;
                        let _ = uc.mem_write(r1 as u64, &dec);
                    }
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, written);
            None
        }
        0x0000_70b8 => {
            // sw_blend_argb8888_over_rgb565(dst, src, dst_stride, src_stride, w, h)
            let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
            let w = read_u32_le(uc, sp) as usize;
            let h = read_u32_le(uc, sp + 4) as usize;
            let dst = r0 as u64;
            let src = r1 as u64;
            let dst_stride = r2 as usize;
            let src_stride = r3 as usize;
            if dst != 0 && src != 0 && w > 0 && h > 0 && w <= 466 && h <= 466 && dst_stride >= w * 2 && src_stride >= w * 4 {
                for y in 0..h {
                    let s_addr = src + (y * src_stride) as u64;
                    let d_addr = dst + (y * dst_stride) as u64;
                    if let (Ok(s_row), Ok(mut d_row)) = (
                        uc.mem_read_as_vec(s_addr, w * 4),
                        uc.mem_read_as_vec(d_addr, w * 2),
                    ) {
                        for x in 0..w {
                            let a = s_row[x * 4 + 3] as u32;
                            if a == 0 {
                                continue;
                            }
                            let sb = (s_row[x * 4] as u32) >> 3;
                            let sg = (s_row[x * 4 + 1] as u32) >> 2;
                            let sr = (s_row[x * 4 + 2] as u32) >> 3;
                            let out_p = if a == 255 {
                                ((sr << 11) | (sg << 5) | sb) as u16
                            } else {
                                let d = u16::from_le_bytes([d_row[x * 2], d_row[x * 2 + 1]]);
                                let dr = ((d >> 11) & 0x1f) as u32;
                                let dg = ((d >> 5) & 0x3f) as u32;
                                let db = (d & 0x1f) as u32;
                                let inv = 255 - a;
                                (((sr * a + dr * inv) / 255) << 11
                                    | ((sg * a + dg * inv) / 255) << 5
                                    | ((sb * a + db * inv) / 255)) as u16
                            };
                            d_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.mem_write(d_addr, &d_row);
                    }
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        0x0000_70d0 => {
            // sw_rotate_matrix_init(out_x=r0, out_y=r1, pivot_x=r2, pivot_y=r3,
            //                       angle_ddeg=sp[0], scale_x=sp[4], scale_y=sp[8], shift=sp[12], mat_ptr=sp[16])
            let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
            let angle_ddeg = read_u32_le(uc, sp) as i32;
            let scale_x = read_u32_le(uc, sp + 4) as i32;
            let scale_y = read_u32_le(uc, sp + 8) as i32;
            let mat_ptr = read_u32_le(uc, sp + 16) as u64;
            if mat_ptr != 0 {
                // Store exact inverse transform parameters for 0x70ec (tag 0x524f5431 "ROT1").
                let mut buf = [0u8; 24];
                buf[0..4].copy_from_slice(&0x524f_5431u32.to_le_bytes());
                buf[4..8].copy_from_slice(&(r2 as i32).to_le_bytes());
                buf[8..12].copy_from_slice(&(r3 as i32).to_le_bytes());
                buf[12..16].copy_from_slice(&angle_ddeg.to_le_bytes());
                buf[16..20].copy_from_slice(&(if scale_x == 0 { 256 } else { scale_x }).to_le_bytes());
                buf[20..24].copy_from_slice(&(if scale_y == 0 { 256 } else { scale_y }).to_le_bytes());
                let _ = uc.mem_write(mat_ptr, &buf);
            }
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        0x0000_70ec => {
            // sw_blend_argb8888_transform_over_rgb565(dst, src, dst_stride, src_stride,
            //                                         src_w, src_h, x1, y1, w, h, mat_ptr)
            let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
            let src_w = read_u32_le(uc, sp) as i32;
            let src_h = read_u32_le(uc, sp + 4) as i32;
            let x1 = read_u32_le(uc, sp + 8) as i32;
            let y1 = read_u32_le(uc, sp + 12) as i32;
            let w = read_u32_le(uc, sp + 16) as usize;
            let h = read_u32_le(uc, sp + 20) as usize;
            let mat_ptr = read_u32_le(uc, sp + 24) as u64;
            let dst = r0 as u64;
            let src = r1 as u64;
            let dst_stride = r2 as usize;
            let src_stride = r3 as usize;
            if dst != 0 && src != 0 && mat_ptr != 0 && src_w > 0 && src_h > 0 && w > 0 && h > 0 && w <= 466 && h <= 466 {
                let mut m = [0u8; 24];
                if uc.mem_read(mat_ptr, &mut m).is_ok()
                    && u32::from_le_bytes([m[0], m[1], m[2], m[3]]) == 0x524f_5431
                {
                    let px = i32::from_le_bytes([m[4], m[5], m[6], m[7]]) as f64;
                    let py = i32::from_le_bytes([m[8], m[9], m[10], m[11]]) as f64;
                    let angle_ddeg = i32::from_le_bytes([m[12], m[13], m[14], m[15]]) as f64;
                    let sx_scale = i32::from_le_bytes([m[16], m[17], m[18], m[19]]) as f64 / 256.0;
                    let sy_scale = i32::from_le_bytes([m[20], m[21], m[22], m[23]]) as f64 / 256.0;
                    let rad = angle_ddeg * std::f64::consts::PI / 1800.0;
                    let cos_a = rad.cos();
                    let sin_a = rad.sin();
                    let src_len = (src_h as usize) * src_stride;
                    if let Ok(s_buf) = uc.mem_read_as_vec(src, src_len) {
                        for y in 0..h {
                            let dy = (y1 + y as i32) as f64 - py;
                            let d_addr = dst + (y * dst_stride) as u64;
                            let Ok(mut d_row) = uc.mem_read_as_vec(d_addr, w * 2) else {
                                continue;
                            };
                            let mut changed = false;
                            for x in 0..w {
                                let dx = (x1 + x as i32) as f64 - px;
                                // Inverse rotation into source space around (pivot_x, pivot_y)
                                let sx = px + (dx * cos_a + dy * sin_a) / sx_scale;
                                let sy = py + (-dx * sin_a + dy * cos_a) / sy_scale;
                                let ix = sx.round() as i32;
                                let iy = sy.round() as i32;
                                if ix < 0 || ix >= src_w || iy < 0 || iy >= src_h {
                                    continue;
                                }
                                let off = (iy as usize) * src_stride + (ix as usize) * 4;
                                let a = s_buf[off + 3] as u32;
                                if a == 0 {
                                    continue;
                                }
                                let sb = (s_buf[off] as u32) >> 3;
                                let sg = (s_buf[off + 1] as u32) >> 2;
                                let sr = (s_buf[off + 2] as u32) >> 3;
                                let out_p = if a == 255 {
                                    ((sr << 11) | (sg << 5) | sb) as u16
                                } else {
                                    let d = u16::from_le_bytes([d_row[x * 2], d_row[x * 2 + 1]]);
                                    let dr = ((d >> 11) & 0x1f) as u32;
                                    let dg = ((d >> 5) & 0x3f) as u32;
                                    let db = (d & 0x1f) as u32;
                                    let inv = 255 - a;
                                    (((sr * a + dr * inv) / 255) << 11
                                        | ((sg * a + dg * inv) / 255) << 5
                                        | ((sb * a + db * inv) / 255)) as u16
                                };
                                d_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                                changed = true;
                            }
                            if changed {
                                let _ = uc.mem_write(d_addr, &d_row);
                            }
                        }
                    }
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        _ => {
            let _ = uc.reg_write(RegisterARM::R0, 0);
            Some(format!(
                "[ROM] stub 0x{slot_addr:08x}(r0=0x{r0:08x}, r1=0x{r1:08x}, r2=0x{r2:08x}) lr=0x{lr:08x} -> 0"
            ))
        }
    }
}

/// Executes a virtual Actions `p_spinor_api` stub when PC enters `SPINOR_STUB_BASE..SPINOR_STUB_END`.
pub fn handle_spinor_stub(
    uc: &mut Unicorn<()>,
    stub_addr: u64,
    nor: Option<&mut NorFlashImage>,
) -> Option<String> {
    let slot_off = (stub_addr - SPINOR_STUB_BASE) as u32;
    let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
    let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
    let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
    let r3 = uc.reg_read(RegisterARM::R3).unwrap_or(0) as u32;
    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;

    match slot_off {
        0x08 => {
            let _ = uc.reg_write(RegisterARM::R0, 0x0018_40c8);
            Some(format!("[ROM-SPINOR] read_chipid(r0=0x{r0:08x}) lr=0x{lr:08x} -> 0x001840c8"))
        }
        0x0c => {
            let val: u64 = if r1 == 0x35 { 0x02 } else { 0x00 };
            let _ = uc.reg_write(RegisterARM::R0, val);
            None
        }
        0x10 => {
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        0x14 => {
            // p_spinor_api->read(sni, addr, dst, len)
            if let Some(img) = nor {
                let len = (r3 as usize).min(MAX_MEMSET_LEN);
                if len > 0 && r2 != 0 {
                    let bytes = img.read(r1, len);
                    let _ = uc.mem_write(r2 as u64, &bytes);
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        0x18 => {
            // p_spinor_api->write(sni, addr, src, len) — in-memory overlay only
            if let Some(img) = nor {
                let len = (r3 as usize).min(MAX_MEMSET_LEN);
                if len > 0 && r2 != 0 {
                    if let Ok(buf) = uc.mem_read_as_vec(r2 as u64, len) {
                        img.write(r1, &buf);
                        if (r1 as usize) + buf.len() <= img.data.len() {
                            let _ = uc.mem_write(0x1200_0000 + r1 as u64, &buf);
                        }
                    }
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        0x1c => {
            // p_spinor_api->erase(sni, addr, len) — in-memory overlay only
            if let Some(img) = nor {
                let len = (r2 as usize).min(MAX_MEMSET_LEN);
                img.erase(r1, len);
                if (r1 as usize) < img.data.len() {
                    let eff = len.min(img.data.len() - r1 as usize);
                    let _ = uc.mem_write(0x1200_0000 + r1 as u64, &vec![0xffu8; eff]);
                }
            }
            let _ = uc.reg_write(RegisterARM::R0, 0);
            Some(format!("[ROM-SPINOR] erase(off=0x{r1:08x}, len=0x{r2:x}) -> 0"))
        }
        0x2c => {
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        _ => {
            let _ = uc.reg_write(RegisterARM::R0, 0);
            Some(format!(
                "[ROM-SPINOR] slot +0x{slot_off:02x}(r0=0x{r0:08x}, r1=0x{r1:08x}, r2=0x{r2:08x}) lr=0x{lr:08x} -> 0"
            ))
        }
    }
}
