mod gfx;
mod lz4;

pub(crate) use lz4::lz4_decompress_block;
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

pub(super) fn read_u32_le(uc: &Unicorn<()>, addr: u64) -> u32 {
    let mut b = [0u8; 4];
    if uc.mem_read(addr, &mut b).is_ok() {
        u32::from_le_bytes(b)
    } else {
        0
    }
}

/// Minimal `cbvprintf(out, ctx, fmt, va_list)` formatter for Zephyr `printk` / `snprintf`.
fn format_cbvprintf(uc: &Unicorn<()>, fmt_addr: u64, va_ptr: u64, trim_newline: bool) -> Vec<u8> {
    let fmt_bytes = read_c_bytes(uc, fmt_addr, 256);
    let mut out: Vec<u8> = Vec::with_capacity(fmt_bytes.len());
    let mut i = 0usize;
    let mut arg_idx = 0u64;

    while i < fmt_bytes.len() {
        let ch = fmt_bytes[i];
        i += 1;
        if ch != b'%' {
            out.push(ch);
            continue;
        }
        if i < fmt_bytes.len() && fmt_bytes[i] == b'%' {
            i += 1;
            out.push(b'%');
            continue;
        }

        let mut zero_pad = false;
        let mut width: usize = 0;
        let mut in_prec = false;
        while i < fmt_bytes.len() {
            let c = fmt_bytes[i];
            if c == b'0' && !in_prec && width == 0 {
                zero_pad = true;
                i += 1;
            } else if c.is_ascii_digit() {
                if !in_prec {
                    width = width * 10 + (c - b'0') as usize;
                }
                i += 1;
            } else if c == b'.' {
                in_prec = true;
                i += 1;
            } else if c == b'*' {
                let dyn_val = read_u32_le(uc, va_ptr.wrapping_add(arg_idx * 4)) as i32;
                arg_idx += 1;
                if !in_prec && dyn_val > 0 {
                    width = (dyn_val as usize).min(32);
                }
                i += 1;
            } else if matches!(c, b'-' | b'+' | b' ' | b'#' | b'l' | b'h' | b'z') {
                i += 1;
            } else {
                break;
            }
        }
        let width = width.min(32);

        let spec = if i < fmt_bytes.len() {
            let s = fmt_bytes[i];
            i += 1;
            s
        } else {
            0
        };
        let arg = read_u32_le(uc, va_ptr.wrapping_add(arg_idx * 4));
        match spec {
            b'd' | b'i' => {
                arg_idx += 1;
                let s = if zero_pad && width > 0 {
                    format!("{:0w$}", arg as i32, w = width)
                } else {
                    format!("{}", arg as i32)
                };
                out.extend_from_slice(s.as_bytes());
            }
            b'u' => {
                arg_idx += 1;
                let s = if zero_pad && width > 0 {
                    format!("{arg:0w$}", w = width)
                } else {
                    format!("{arg}")
                };
                out.extend_from_slice(s.as_bytes());
            }
            b'x' => {
                arg_idx += 1;
                let s = if zero_pad && width > 0 {
                    format!("{arg:0w$x}", w = width)
                } else {
                    format!("{arg:x}")
                };
                out.extend_from_slice(s.as_bytes());
            }
            b'X' => {
                arg_idx += 1;
                let s = if zero_pad && width > 0 {
                    format!("{arg:0w$X}", w = width)
                } else {
                    format!("{arg:X}")
                };
                out.extend_from_slice(s.as_bytes());
            }
            b'p' => {
                arg_idx += 1;
                out.extend_from_slice(format!("0x{arg:08x}").as_bytes());
            }
            b's' => {
                arg_idx += 1;
                out.extend_from_slice(&read_c_bytes(uc, arg as u64, 128));
            }
            b'c' => {
                arg_idx += 1;
                out.push((arg & 0xff) as u8);
            }
            other => {
                out.push(b'%');
                if other != 0 {
                    out.push(other);
                }
            }
        }
    }

    if trim_newline {
        while matches!(out.last(), Some(b'\r' | b'\n')) {
            out.pop();
        }
    }
    out
}

fn read_c_bytes(uc: &Unicorn<()>, addr: u64, max_len: usize) -> Vec<u8> {
    if addr == 0 {
        return b"(null)".to_vec();
    }
    let mut bytes = Vec::new();
    let mut buf = [0u8; 1];
    for i in 0..max_len {
        if uc.mem_read(addr + i as u64, &mut buf).is_err() || buf[0] == 0 {
            break;
        }
        bytes.push(buf[0]);
    }
    bytes
}

/// Raw LZ4 block decompressor matching Actions Mask ROM slot `0x0000_7090`
/// (`LZ4_decompress_safe(src, dst, src_len, dst_cap)`).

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
        0x0000_703c => {
            // strrchr(const char *s, int c)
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
        0x0000_7050 => {
            // strtok_r(char *str, const char *delim, char **saveptr)
            let save_ptr = r2 as u64;
            let delim = read_c_string(uc, r1 as u64, 64).into_bytes();
            let mut cur = if r0 != 0 {
                r0 as u64
            } else if save_ptr != 0 {
                let mut spb = [0u8; 4];
                if uc.mem_read(save_ptr, &mut spb).is_ok() {
                    u32::from_le_bytes(spb) as u64
                } else {
                    0
                }
            } else {
                0
            };
            let mut tok_start = 0u64;
            let mut b = [0u8; 1];
            if cur != 0 {
                // Skip leading delimiters
                loop {
                    if uc.mem_read(cur, &mut b).is_err() || b[0] == 0 {
                        cur = 0;
                        break;
                    }
                    if !delim.contains(&b[0]) {
                        break;
                    }
                    cur += 1;
                }
                if cur != 0 {
                    tok_start = cur;
                    loop {
                        if uc.mem_read(cur, &mut b).is_err() || b[0] == 0 {
                            cur = 0;
                            break;
                        }
                        if delim.contains(&b[0]) {
                            let _ = uc.mem_write(cur, &[0u8]);
                            cur += 1;
                            break;
                        }
                        cur += 1;
                    }
                }
            }
            if save_ptr != 0 {
                let _ = uc.mem_write(save_ptr, &(cur as u32).to_le_bytes());
            }
            let _ = uc.reg_write(RegisterARM::R0, tok_start);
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
            // Detect Zephyr `snprintf_out(c, ctx)` (`ldr r2, [r1, #4]; cmp r2, #2; ...`)
            // so `snprintf` / `vsnprintf` write formatted bytes directly into `ctx->cur`!
            let mut op = [0u8; 4];
            let is_snprintf = r0 != 0
                && r1 != 0
                && uc.mem_read((r0 & !1) as u64, &mut op).is_ok()
                && op == [0x4a, 0x68, 0x02, 0x2a];
            if is_snprintf {
                let bytes = format_cbvprintf(uc, r2 as u64, r3 as u64, false);
                let cur = read_u32_le(uc, r1 as u64) as u64;
                let rem = read_u32_le(uc, r1 as u64 + 4) as i32;
                if cur != 0 && rem > 1 {
                    let max_write = (rem - 1) as usize;
                    let n = bytes.len().min(max_write);
                    let _ = uc.mem_write(cur, &bytes[..n]);
                    let new_cur = (cur as u32).wrapping_add(n as u32);
                    let new_rem = rem - n as i32;
                    let _ = uc.mem_write(r1 as u64, &new_cur.to_le_bytes());
                    let _ = uc.mem_write(r1 as u64 + 4, &new_rem.to_le_bytes());
                }
                let _ = uc.reg_write(RegisterARM::R0, bytes.len() as u64);
                None
            } else {
                let bytes = format_cbvprintf(uc, r2 as u64, r3 as u64, true);
                let msg = String::from_utf8_lossy(&bytes).into_owned();
                let _ = uc.reg_write(RegisterARM::R0, bytes.len() as u64);
                Some(format!("[ZEPHYR] {msg}"))
            }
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
        0x0000_70a0 => {
            gfx::sw_blend_a8_over_rgb565(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70a8 => {
            gfx::sw_blend_argb8565_over_rgb565(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70b0 => {
            // cf = 21 (`0x70b0 -> 0x0000_7b41`): verified real silicon 24-bit ARGB6666
            gfx::sw_blend_argb6666_over_rgb565(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70b8 => {
            gfx::sw_blend_argb8888_over_rgb565(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70c0 => {
            // sw_cos30(uint16_t angle_d10): angle in tenths of a degree (0..=3600) -> Q30 fixed-point
            let rad = ((r0 % 3600) as f64) * std::f64::consts::PI / 1800.0;
            let q30 = (rad.cos() * (1u64 << 30) as f64).round() as i32;
            let _ = uc.reg_write(RegisterARM::R0, q30 as u32 as u64);
            None
        }
        0x0000_70c4 => {
            // sw_sin30(uint16_t angle_d10): angle in tenths of a degree (0..=3600) -> Q30 fixed-point
            let rad = ((r0 % 3600) as f64) * std::f64::consts::PI / 1800.0;
            let q30 = (rad.sin() * (1u64 << 30) as f64).round() as i32;
            let _ = uc.reg_write(RegisterARM::R0, q30 as u32 as u64);
            None
        }
        0x0000_70c8 => {
            gfx::sw_rotate_point(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70d0 => {
            gfx::sw_rotate_matrix_init(uc, r2, r3);
            None
        }
        0x0000_70d4 => {
            gfx::sw_blend_rgb565_transform_over_rgb565(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70dc => {
            gfx::sw_blend_argb8565_transform_over_rgb565(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70e4 => {
            // cf = 21 (`0x70e4 -> 0x0000_8fcd`): verified real silicon 24-bit ARGB6666 transform
            gfx::sw_blend_argb6666_transform_over_rgb565(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70cc => {
            gfx::sw_transform_area_get_bound(uc, r0, r1, r2, r3);
            None
        }
        0x0000_70ec => {
            gfx::sw_blend_argb8888_transform_over_rgb565(uc, r0, r1, r2, r3);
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
            // p_spinor_api->write(sni, addr, src, len) — NOR-accurate 1->0 programming,
            // synced directly to the zero-copy XIP window at 0x1200_0000.
            if let Some(img) = nor {
                let len = (r3 as usize).min(MAX_MEMSET_LEN);
                if len > 0 && r2 != 0 {
                    if let Ok(buf) = uc.mem_read_as_vec(r2 as u64, len) {
                        img.program_nor(r1, &buf);
                        if (r1 as usize) < img.data.len() {
                            let end = ((r1 as usize) + buf.len()).min(img.data.len());
                            let _ = uc.mem_write(
                                0x1200_0000 + r1 as u64,
                                &img.data[r1 as usize..end],
                            );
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
        0x20 => {
            // p_spinor_api->read_unique_id / write_enable
            let _ = uc.reg_write(RegisterARM::R0, 0);
            None
        }
        0x24 => {
            // p_spinor_api->flash_size() -> 16 MiB
            let _ = uc.reg_write(RegisterARM::R0, crate::flash::NOR_FLASH_SIZE as u64);
            None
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

#[cfg(test)]
mod tests {
    use super::*;
    use unicorn_engine::unicorn_const::{Arch, Mode};

    #[test]
    fn rom_strrchr_and_strtok_r_match_c_semantics() {
        let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
        install_virtual_rom(&mut uc).unwrap();
        uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
        uc.mem_write(0x2ff0_0000, b"a:b:c\0").unwrap();
        // strrchr("a:b:c", ':') -> 0x2ff0_0003
        uc.reg_write(RegisterARM::R0, 0x2ff0_0000).unwrap();
        uc.reg_write(RegisterARM::R1, b':' as u64).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x3c);
        assert_eq!(uc.reg_read(RegisterARM::R0).unwrap(), 0x2ff0_0003);

        // strtok_r("x,y,z", ",", &save)
        uc.mem_write(0x2ff0_0100, b"x,y,z\0").unwrap();
        uc.mem_write(0x2ff0_0200, b",\0").unwrap();
        uc.mem_write(0x2ff0_0300, &0u32.to_le_bytes()).unwrap();
        uc.reg_write(RegisterARM::R0, 0x2ff0_0100).unwrap();
        uc.reg_write(RegisterARM::R1, 0x2ff0_0200).unwrap();
        uc.reg_write(RegisterARM::R2, 0x2ff0_0300).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
        assert_eq!(read_c_string(&uc, uc.reg_read(RegisterARM::R0).unwrap(), 16), "x");
        uc.reg_write(RegisterARM::R0, 0).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
        assert_eq!(read_c_string(&uc, uc.reg_read(RegisterARM::R0).unwrap(), 16), "y");
        uc.reg_write(RegisterARM::R0, 0).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
        assert_eq!(read_c_string(&uc, uc.reg_read(RegisterARM::R0).unwrap(), 16), "z");
        uc.reg_write(RegisterARM::R0, 0).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
        assert_eq!(uc.reg_read(RegisterARM::R0).unwrap(), 0);
    }

    #[test]
    fn rom_sw_cos30_and_sin30_return_q30_values() {
        let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
        install_virtual_rom(&mut uc).unwrap();
        let q30 = 1i32 << 30;
        let call = |uc: &mut Unicorn<()>, slot: u64, angle: u64| -> i32 {
            uc.reg_write(RegisterARM::R0, angle).unwrap();
            handle_rom_stub(uc, ROM_STUB_BASE + slot);
            uc.reg_read(RegisterARM::R0).unwrap() as u32 as i32
        };
        assert_eq!(call(&mut uc, 0xc0, 0), q30);
        assert_eq!(call(&mut uc, 0xc4, 0), 0);
        assert_eq!(call(&mut uc, 0xc0, 900), 0);
        assert_eq!(call(&mut uc, 0xc4, 900), q30);
        assert_eq!(call(&mut uc, 0xc0, 1800), -q30);
        assert_eq!(call(&mut uc, 0xc4, 1800), 0);
        assert_eq!(call(&mut uc, 0xc0, 2700), 0);
        assert_eq!(call(&mut uc, 0xc4, 2700), -q30);
        assert_eq!(call(&mut uc, 0xc0, 3600), q30);
    }

    #[test]
    fn rom_sw_blend_a8_over_rgb565_blends_zero_half_and_full_alpha() {
        let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
        install_virtual_rom(&mut uc).unwrap();
        uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
        // 3 RGB565 pixels initialized to black (0x0000)
        let dst = 0x2ff0_0100u32;
        let mask = 0x2ff0_0200u32;
        let sp = 0x2ff0_0300u32;
        uc.mem_write(dst as u64, &[0u8; 6]).unwrap();
        uc.mem_write(mask as u64, &[0u8, 128u8, 255u8]).unwrap();
        uc.mem_write(sp as u64, &3u32.to_le_bytes()).unwrap(); // mask_stride
        uc.mem_write((sp + 4) as u64, &3u32.to_le_bytes()).unwrap(); // w
        uc.mem_write((sp + 8) as u64, &1u32.to_le_bytes()).unwrap(); // h
        uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
        uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
        uc.reg_write(RegisterARM::R1, mask as u64).unwrap();
        uc.reg_write(RegisterARM::R2, 0xffff_0000u64).unwrap(); // opaque red
        uc.reg_write(RegisterARM::R3, 6u64).unwrap(); // dst_stride
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xa0);
        let out = uc.mem_read_as_vec(dst as u64, 6).unwrap();
        let p0 = u16::from_le_bytes([out[0], out[1]]);
        let p1 = u16::from_le_bytes([out[2], out[3]]);
        let p2 = u16::from_le_bytes([out[4], out[5]]);
        assert_eq!(p0, 0x0000); // alpha 0 -> unchanged
        assert!(p1 > 0 && p1 < 0xf800); // alpha 128 -> half red
        assert_eq!(p2, 0xf800); // alpha 255 -> full red
    }

    #[test]
    fn rom_sw_rotate_point_rotates_90_degrees_around_pivot() {
        let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
        install_virtual_rom(&mut uc).unwrap();
        uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
        let ox = 0x2ff0_0100u32;
        let oy = 0x2ff0_0104u32;
        let sp = 0x2ff0_0200u32;
        // Rotate (20, 10) by +90 deg around pivot (10, 10) with scale=256 (1.0), shift=8 -> (10, 20)
        for (i, w) in [10i32, 10, 900, 256, 256, 8].iter().enumerate() {
            uc.mem_write((sp + (i * 4) as u32) as u64, &w.to_le_bytes()).unwrap();
        }
        uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
        uc.reg_write(RegisterARM::R0, ox as u64).unwrap();
        uc.reg_write(RegisterARM::R1, oy as u64).unwrap();
        uc.reg_write(RegisterARM::R2, 20).unwrap();
        uc.reg_write(RegisterARM::R3, 10).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xc8);
        assert_eq!(read_u32_le(&uc, ox as u64) as i32, 10);
        assert_eq!(read_u32_le(&uc, oy as u64) as i32, 20);
    }

    #[test]
    fn rom_sw_blend_argb8565_over_rgb565_blends_alpha() {
        let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
        install_virtual_rom(&mut uc).unwrap();
        uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
        let dst = 0x2ff0_0100u32;
        let src = 0x2ff0_0200u32;
        let sp = 0x2ff0_0300u32;
        // 3 RGB565 black pixels
        uc.mem_write(dst as u64, &[0u8; 6]).unwrap();
        // 3 ARGB8565 pixels (RGB565 LE + alpha): pure green (0x07e0) at alpha 0, 128, 255
        let mut s_buf = [0u8; 9];
        for (i, a) in [0u8, 128u8, 255u8].iter().enumerate() {
            s_buf[i * 3..i * 3 + 2].copy_from_slice(&0x07e0u16.to_le_bytes());
            s_buf[i * 3 + 2] = *a;
        }
        uc.mem_write(src as u64, &s_buf).unwrap();
        uc.mem_write(sp as u64, &3u32.to_le_bytes()).unwrap(); // w
        uc.mem_write((sp + 4) as u64, &1u32.to_le_bytes()).unwrap(); // h
        uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
        uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
        uc.reg_write(RegisterARM::R1, src as u64).unwrap();
        uc.reg_write(RegisterARM::R2, 6).unwrap(); // dst_stride
        uc.reg_write(RegisterARM::R3, 9).unwrap(); // src_stride
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xa8);
        let out = uc.mem_read_as_vec(dst as u64, 6).unwrap();
        let p0 = u16::from_le_bytes([out[0], out[1]]);
        let p1 = u16::from_le_bytes([out[2], out[3]]);
        let p2 = u16::from_le_bytes([out[4], out[5]]);
        assert_eq!(p0, 0x0000);
        assert!(p1 > 0 && p1 < 0x07e0);
        assert_eq!(p2, 0x07e0);
    }

    #[test]
    fn rom_sw_blend_transform_rgb565_and_argb8565_copy_and_blend() {
        let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
        install_virtual_rom(&mut uc).unwrap();
        uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
        let mat = 0x2ff0_0400u32;
        let sp = 0x2ff0_0300u32;
        // Identity transform: angle=0, scale=(256, 256), pivot=(0, 0)
        for (i, w) in [0i32, 0, 0, 256, 256].iter().enumerate() {
            uc.mem_write((sp + (i * 4) as u32) as u64, &w.to_le_bytes()).unwrap();
        }
        uc.mem_write((sp + 16) as u64, &mat.to_le_bytes()).unwrap();
        uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xd0);

        // Set up 11-arg transform blit stack: src_w=2, src_h=1, x1=0, y1=0, w=2, h=1, mat_ptr=mat
        for (i, w) in [2u32, 1, 0, 0, 2, 1, mat].iter().enumerate() {
            uc.mem_write((sp + (i * 4) as u32) as u64, &w.to_le_bytes()).unwrap();
        }
        let dst = 0x2ff0_0100u32;
        let src = 0x2ff0_0200u32;
        // 1. 0x70d4 RGB565 identity transform copy
        uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
        let mut s565 = [0u8; 4];
        s565[0..2].copy_from_slice(&0xf800u16.to_le_bytes());
        s565[2..4].copy_from_slice(&0x001fu16.to_le_bytes());
        uc.mem_write(src as u64, &s565).unwrap();
        uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
        uc.reg_write(RegisterARM::R1, src as u64).unwrap();
        uc.reg_write(RegisterARM::R2, 4).unwrap();
        uc.reg_write(RegisterARM::R3, 4).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xd4);
        assert_eq!(uc.mem_read_as_vec(dst as u64, 4).unwrap(), s565);

        // 2. 0x70dc ARGB8565 identity transform blend (px0 alpha=0, px1 alpha=255 green)
        uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
        let mut s8565 = [0u8; 6];
        s8565[0..2].copy_from_slice(&0xf800u16.to_le_bytes());
        s8565[2] = 0; // transparent
        s8565[3..5].copy_from_slice(&0x07e0u16.to_le_bytes());
        s8565[5] = 255; // opaque green
        uc.mem_write(src as u64, &s8565).unwrap();
        uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
        uc.reg_write(RegisterARM::R1, src as u64).unwrap();
        uc.reg_write(RegisterARM::R2, 4).unwrap();
        uc.reg_write(RegisterARM::R3, 6).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xdc);
        let out = uc.mem_read_as_vec(dst as u64, 4).unwrap();
        assert_eq!(u16::from_le_bytes([out[0], out[1]]), 0x0000);
        assert_eq!(u16::from_le_bytes([out[2], out[3]]), 0x07e0);

        // 3. 0x70b0 (cf=21 direct) & 0x70e4 (cf=21 transform) — real silicon ARGB6666!
        //    Pack (A=0, R=0x3f, G=0, B=0) and (A=0x3f, R=0, G=0x3f, B=0) into 24-bit LE:
        let px_a0: u32 = 0x3f << 12;
        let px_green: u32 = (0x3f << 18) | (0x3f << 6);
        let src_6666 = [
            px_a0.to_le_bytes()[0], px_a0.to_le_bytes()[1], px_a0.to_le_bytes()[2],
            px_green.to_le_bytes()[0], px_green.to_le_bytes()[1], px_green.to_le_bytes()[2],
        ];
        uc.mem_write(src as u64, &src_6666).unwrap();
        uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
        uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xe4);
        let out_e4 = uc.mem_read_as_vec(dst as u64, 4).unwrap();
        assert_eq!(u16::from_le_bytes([out_e4[0], out_e4[1]]), 0x0000);
        assert_eq!(u16::from_le_bytes([out_e4[2], out_e4[3]]), 0x07e0);

        uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
        uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
        uc.mem_write(sp as u64, &2u32.to_le_bytes()).unwrap(); // w
        uc.mem_write((sp + 4) as u64, &1u32.to_le_bytes()).unwrap(); // h
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xb0);
        let out_b0 = uc.mem_read_as_vec(dst as u64, 4).unwrap();
        assert_eq!(u16::from_le_bytes([out_b0[0], out_b0[1]]), 0x0000);
        assert_eq!(u16::from_le_bytes([out_b0[2], out_b0[3]]), 0x07e0);
    }

    #[test]
    fn rom_70b0_argb6666_matches_real_silicon_maskrom() {
        let rom_path = std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../captures/maskrom_64k.bin"
        ));
        if !rom_path.is_file() {
            return;
        }
        let real_rom = std::fs::read(rom_path).expect("read maskrom_64k.bin");
        assert_eq!(real_rom.len(), 65_536);

        let mut uc = Unicorn::new(unicorn_engine::unicorn_const::Arch::ARM, unicorn_engine::unicorn_const::Mode::THUMB | unicorn_engine::unicorn_const::Mode::MCLASS).unwrap();
        uc.mem_map(0x0000_0000, 0x1_0000, Prot::ALL).unwrap();
        uc.mem_write(0x0000_0000, &real_rom).unwrap();
        uc.mem_map(0x2ff0_0000, 0x1_0000, Prot::ALL).unwrap();

        let sp = 0x2ff0_f000u32;
        let dst_si = 0x2ff0_0100u32;
        let dst_rs = 0x2ff0_0200u32;
        let src = 0x2ff0_0300u32;
        let sentinel = 0x0000_fffeu32;
        uc.mem_write(sp as u64, &8u32.to_le_bytes()).unwrap(); // w = 8
        uc.mem_write((sp + 4) as u64, &1u32.to_le_bytes()).unwrap(); // h = 1

        let alphas: [u32; 8] = [0, 1, 15, 31, 32, 48, 62, 63];
        let src_colors: [(u32, u32, u32); 8] = [
            (0x3f, 0x00, 0x00), (0x00, 0x3f, 0x00), (0x00, 0x00, 0x3f), (0x3f, 0x3f, 0x3f),
            (0x25, 0x1a, 0x0d), (0x12, 0x2b, 0x34), (0x39, 0x07, 0x2e), (0x1f, 0x1f, 0x1f),
        ];
        let mut s_bytes = Vec::with_capacity(24);
        for (&a, &(r, g, b)) in alphas.iter().zip(src_colors.iter()) {
            let p = (a << 18) | (r << 12) | (g << 6) | b;
            s_bytes.extend_from_slice(&p.to_le_bytes()[..3]);
        }
        uc.mem_write(src as u64, &s_bytes).unwrap();

        for &bg in &[0x0000u16, 0xffff, 0xf800, 0x07e0, 0x001f, 0x5aa5] {
            let mut bg_row = Vec::with_capacity(16);
            for _ in 0..8 {
                bg_row.extend_from_slice(&bg.to_le_bytes());
            }
            uc.mem_write(dst_si as u64, &bg_row).unwrap();
            uc.mem_write(dst_rs as u64, &bg_row).unwrap();

            // Run REAL ATS3085S silicon routine at 0x70b0 -> 0x7b41 in Unicorn!
            let entry = u32::from_le_bytes(real_rom[0x70b0..0x70b4].try_into().unwrap());
            uc.reg_write(RegisterARM::R0, dst_si as u64).unwrap();
            uc.reg_write(RegisterARM::R1, src as u64).unwrap();
            uc.reg_write(RegisterARM::R2, 16).unwrap();
            uc.reg_write(RegisterARM::R3, 24).unwrap();
            uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
            uc.reg_write(RegisterARM::LR, (sentinel | 1) as u64).unwrap();
            uc.emu_start(entry as u64, sentinel as u64, 0, 100_000).unwrap();

            // Run our Rust stub!
            uc.reg_write(RegisterARM::R0, dst_rs as u64).unwrap();
            uc.reg_write(RegisterARM::R1, src as u64).unwrap();
            uc.reg_write(RegisterARM::R2, 16).unwrap();
            uc.reg_write(RegisterARM::R3, 24).unwrap();
            uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
            handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xb0);

            let si_out = uc.mem_read_as_vec(dst_si as u64, 16).unwrap();
            let rs_out = uc.mem_read_as_vec(dst_rs as u64, 16).unwrap();
            assert_eq!(rs_out, si_out, "mismatch vs real silicon 0x70b0 for bg=0x{bg:04x}");
        }
    }
}
