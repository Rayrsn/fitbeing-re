use super::read_u32_le;
use unicorn_engine::{RegisterARM, Unicorn};

/// `0x0000_70c8`: `sw_rotate_point(out_x, out_y, x, y, pivot_x, pivot_y, angle_d10, scale_x, scale_y, shift)`
///
/// Verified from `v1.0.6` @ `0x1019_9340..0x1019_93f2` (uniform-scale fast path of the 2D
/// Q30 fixed-point rotation transform).
pub(super) fn sw_rotate_point(uc: &mut Unicorn<()>, r0: u32, r1: u32, r2: u32, r3: u32) {
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
    let pivot_x = read_u32_le(uc, sp) as i32 as i64;
    let pivot_y = read_u32_le(uc, sp + 4) as i32 as i64;
    let angle_d10 = read_u32_le(uc, sp + 8) as i32;
    let scale_x = read_u32_le(uc, sp + 12) as i32 as i64;
    let scale_y = read_u32_le(uc, sp + 16) as i32 as i64;
    let shift = read_u32_le(uc, sp + 20).min(16);

    let dx = ((r2 as i32 as i64) - pivot_x) * scale_x;
    let dy = ((r3 as i32 as i64) - pivot_y) * scale_y;
    let rad = (angle_d10 as f64) * std::f64::consts::PI / 1800.0;
    let cos_q30 = (rad.cos() * (1u64 << 30) as f64).round() as i64;
    let sin_q30 = (rad.sin() * (1u64 << 30) as f64).round() as i64;
    let total_shift = 30 + shift;
    let out_x = (((dx * cos_q30 - dy * sin_q30) >> total_shift) + pivot_x) as i32;
    let out_y = (((dx * sin_q30 + dy * cos_q30) >> total_shift) + pivot_y) as i32;
    if r0 != 0 {
        let _ = uc.mem_write(r0 as u64, &out_x.to_le_bytes());
    }
    if r1 != 0 {
        let _ = uc.mem_write(r1 as u64, &out_y.to_le_bytes());
    }
    let _ = uc.reg_write(RegisterARM::R0, 0);
}

/// `0x0000_70cc`: `sw_transform_area_get_bound(out_x1, out_y1, out_x2, out_y2, x1, y1, x2, y2, pivot_x, pivot_y, angle_decideg, zoom_x, zoom_y, shift)`
///
/// Computes the axis-aligned bounding box of a rectangle scaled by `(zoom_x, zoom_y) / (1 << shift)`
/// and rotated by `angle_decideg / 10` degrees around `(pivot_x, pivot_y)`.
pub(super) fn sw_transform_area_get_bound(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
    let x1 = read_u32_le(uc, sp) as i32;
    let y1 = read_u32_le(uc, sp + 4) as i32;
    let x2 = read_u32_le(uc, sp + 8) as i32;
    let y2 = read_u32_le(uc, sp + 12) as i32;
    let pivot_x = read_u32_le(uc, sp + 16) as i32;
    let pivot_y = read_u32_le(uc, sp + 20) as i32;
    let angle_decideg = read_u32_le(uc, sp + 24) as i32;
    let zoom_x = read_u32_le(uc, sp + 28) as i32;
    let zoom_y = read_u32_le(uc, sp + 32) as i32;
    let shift = read_u32_le(uc, sp + 36).min(16);

    let scale = (1u32 << shift) as f64;
    let zx = (zoom_x as f64) / scale;
    let zy = (zoom_y as f64) / scale;
    let rad = (angle_decideg as f64) * std::f64::consts::PI / 1800.0;
    let (sin_a, cos_a) = rad.sin_cos();

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &(cx, cy) in &[(x1, y1), (x2, y1), (x1, y2), (x2, y2)] {
        let dx = (cx - pivot_x) as f64 * zx;
        let dy = (cy - pivot_y) as f64 * zy;
        let tx = dx * cos_a - dy * sin_a + pivot_x as f64;
        let ty = dx * sin_a + dy * cos_a + pivot_y as f64;
        min_x = min_x.min(tx);
        max_x = max_x.max(tx);
        min_y = min_y.min(ty);
        max_y = max_y.max(ty);
    }
    let ox1 = (min_x.floor() as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let oy1 = (min_y.floor() as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let ox2 = (max_x.ceil() as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    let oy2 = (max_y.ceil() as i32).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    if r0 != 0 {
        let _ = uc.mem_write(r0 as u64, &ox1.to_le_bytes());
    }
    if r1 != 0 {
        let _ = uc.mem_write(r1 as u64, &oy1.to_le_bytes());
    }
    if r2 != 0 {
        let _ = uc.mem_write(r2 as u64, &ox2.to_le_bytes());
    }
    if r3 != 0 {
        let _ = uc.mem_write(r3 as u64, &oy2.to_le_bytes());
    }
}

/// `0x0000_70a0`: `sw_blend_a8_over_rgb565(dst, mask, color_argb, dst_stride, mask_stride, w, h)`
///
/// Verified from `v1.0.6` caller @ `0x1019_8784..0x1019_87f0` (blends an A8 alpha mask in
/// `color_argb` onto an RGB565 destination buffer).
pub(super) fn sw_blend_a8_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
    let mask_stride = read_u32_le(uc, sp) as usize;
    let w = read_u32_le(uc, sp + 4) as usize;
    let h = read_u32_le(uc, sp + 8) as usize;
    let dst = r0 as u64;
    let mask = r1 as u64;
    let dst_stride = r3 as usize;
    let ca = (r2 >> 24) & 0xff;
    let sr = ((r2 >> 16) & 0xff) >> 3;
    let sg = ((r2 >> 8) & 0xff) >> 2;
    let sb = (r2 & 0xff) >> 3;

    if dst != 0
        && mask != 0
        && ca > 0
        && w > 0
        && h > 0
        && w <= 466
        && h <= 466
        && dst_stride >= w * 2
        && mask_stride >= w
    {
        for y in 0..h {
            let m_addr = mask + (y * mask_stride) as u64;
            let d_addr = dst + (y * dst_stride) as u64;
            if let (Ok(m_row), Ok(mut d_row)) = (
                uc.mem_read_as_vec(m_addr, w),
                uc.mem_read_as_vec(d_addr, w * 2),
            ) {
                for x in 0..w {
                    let a = ((m_row[x] as u32) * ca) / 255;
                    if a == 0 {
                        continue;
                    }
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
}

/// `0x0000_70a8`: `sw_blend_argb8565_over_rgb565(dst, src, dst_stride, src_stride, w, h)`
///
/// Verified from `v1.0.6` `tbb` @ `0x1013_e06a` (`cf = 5 = LV_IMG_CF_TRUE_COLOR_ALPHA` ->
/// `0x1019_88c0` -> `0x70a8`; 3 bytes/pixel: `b0..b1 = RGB565 LE`, `b2 = alpha`).
pub(super) fn sw_blend_argb8565_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
    let w = read_u32_le(uc, sp) as usize;
    let h = read_u32_le(uc, sp + 4) as usize;
    let dst = r0 as u64;
    let src = r1 as u64;
    let dst_stride = r2 as usize;
    let src_stride = r3 as usize;
    if dst != 0
        && src != 0
        && w > 0
        && h > 0
        && w <= 466
        && h <= 466
        && dst_stride >= w * 2
        && src_stride >= w * 3
    {
        for y in 0..h {
            let s_addr = src + (y * src_stride) as u64;
            let d_addr = dst + (y * dst_stride) as u64;
            if let (Ok(s_row), Ok(mut d_row)) = (
                uc.mem_read_as_vec(s_addr, w * 3),
                uc.mem_read_as_vec(d_addr, w * 2),
            ) {
                for x in 0..w {
                    let a = s_row[x * 3 + 2] as u32;
                    if a == 0 {
                        continue;
                    }
                    let s = u16::from_le_bytes([s_row[x * 3], s_row[x * 3 + 1]]);
                    let out_p = if a == 255 {
                        s
                    } else {
                        let sr = ((s >> 11) & 0x1f) as u32;
                        let sg = ((s >> 5) & 0x3f) as u32;
                        let sb = (s & 0x1f) as u32;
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
}

/// Decodes one 24-bit LE `ARGB6666` pixel (`cf = 21`, verified from real ATS3085S silicon
/// Mask ROM @ `0x0000_7b90..0x0000_7c16`): `A=[23:18]`, `R=[17:12]`, `G=[11:6]`, `B=[5:0]`.
/// Blends 6-bit source channels over an RGB565 destination using the exact ROM shift/mask math.
#[inline]
fn blend_argb6666_over_rgb565_px(b0: u8, b1: u8, b2: u8, dst: u16) -> u16 {
    let p = (b0 as u32) | ((b1 as u32) << 8) | ((b2 as u32) << 16);
    let a = (p >> 18) & 0x3f;
    if a == 0 {
        return dst;
    }
    let sr = (p >> 12) & 0x3f;
    let sg = (p >> 6) & 0x3f;
    let sb = p & 0x3f;
    if a == 0x3f {
        return (((sr & 0x3e) << 10) | (sg << 5) | (sb >> 1)) as u16;
    }
    let inv = a ^ 0x3f;
    let dr5 = ((dst >> 11) & 0x1f) as u32;
    let dr = (dr5 << 1) | (dr5 & 1);
    let dg = ((dst >> 5) & 0x3f) as u32;
    let db5 = (dst & 0x1f) as u32;
    let db = (db5 << 1) | (db5 & 1);
    let r = (sr * a + dr * inv) & 0xf80;
    let g = (sg * a + dg * inv) >> 1;
    let b = (sb * a + db * inv) >> 7;
    ((r << 4) | (g & 0x7e0) | b) as u16
}

/// `0x0000_70b0`: `sw_blend_argb6666_over_rgb565(dst, src, dst_stride, src_stride, w, h)`
///
/// Verified from real ATS3085S silicon Mask ROM (`0x70b0 -> 0x0000_7b41`, `cf = 21`).
pub(super) fn sw_blend_argb6666_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
    let w = read_u32_le(uc, sp) as usize;
    let h = read_u32_le(uc, sp + 4) as usize;
    let dst = r0 as u64;
    let src = r1 as u64;
    let dst_stride = r2 as usize;
    let src_stride = r3 as usize;
    if dst != 0
        && src != 0
        && w > 0
        && h > 0
        && w <= 466
        && h <= 466
        && dst_stride >= w * 2
        && src_stride >= w * 3
    {
        for y in 0..h {
            let s_addr = src + (y * src_stride) as u64;
            let d_addr = dst + (y * dst_stride) as u64;
            if let (Ok(s_row), Ok(mut d_row)) = (
                uc.mem_read_as_vec(s_addr, w * 3),
                uc.mem_read_as_vec(d_addr, w * 2),
            ) {
                for x in 0..w {
                    let o = x * 3;
                    let d = u16::from_le_bytes([d_row[x * 2], d_row[x * 2 + 1]]);
                    let out_p = blend_argb6666_over_rgb565_px(s_row[o], s_row[o + 1], s_row[o + 2], d);
                    d_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                }
                let _ = uc.mem_write(d_addr, &d_row);
            }
        }
    }
    let _ = uc.reg_write(RegisterARM::R0, 0);
}

/// `0x0000_70b8`: `sw_blend_argb8888_over_rgb565(dst, src, dst_stride, src_stride, w, h)`
pub(super) fn sw_blend_argb8888_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    // sw_blend_argb8888_over_rgb565(dst, src, dst_stride, src_stride, w, h)
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0);
    let w = read_u32_le(uc, sp) as usize;
    let h = read_u32_le(uc, sp + 4) as usize;
    let dst = r0 as u64;
    let src = r1 as u64;
    let dst_stride = r2 as usize;
    let src_stride = r3 as usize;
    if dst != 0
        && src != 0
        && w > 0
        && h > 0
        && w <= 466
        && h <= 466
        && dst_stride >= w * 2
        && src_stride >= w * 4
    {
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
}

/// `0x0000_70d0`: `sw_rotate_matrix_init(...)`
pub(super) fn sw_rotate_matrix_init(uc: &mut Unicorn<()>, r2: u32, r3: u32) {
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
}

#[derive(Clone, Copy)]
enum TransformSrcFmt {
    Rgb565,   // 0x70d4 (cf = 4)
    Argb8565, // 0x70dc (cf = 5)
    Argb6666, // 0x70e4 (cf = 21)
    Argb8888, // 0x70ec (cf = 27)
}

fn sw_blend_transform_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
    fmt: TransformSrcFmt,
) {
    // (dst, src, dst_stride, src_stride, src_w, src_h, x1, y1, w, h, mat_ptr)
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
    let bpp = match fmt {
        TransformSrcFmt::Rgb565 => 2usize,
        TransformSrcFmt::Argb8565 | TransformSrcFmt::Argb6666 => 3usize,
        TransformSrcFmt::Argb8888 => 4usize,
    };
    if dst != 0
        && src != 0
        && mat_ptr != 0
        && src_w > 0
        && src_h > 0
        && w > 0
        && h > 0
        && w <= 466
        && h <= 466
    {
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
                        let sx = px + (dx * cos_a + dy * sin_a) / sx_scale;
                        let sy = py + (-dx * sin_a + dy * cos_a) / sy_scale;
                        let ix = sx.round() as i32;
                        let iy = sy.round() as i32;
                        if ix < 0 || ix >= src_w || iy < 0 || iy >= src_h {
                            continue;
                        }
                        let off = (iy as usize) * src_stride + (ix as usize) * bpp;
                        if matches!(fmt, TransformSrcFmt::Argb6666) {
                            let d = u16::from_le_bytes([d_row[x * 2], d_row[x * 2 + 1]]);
                            let out_p = blend_argb6666_over_rgb565_px(
                                s_buf[off],
                                s_buf[off + 1],
                                s_buf[off + 2],
                                d,
                            );
                            if out_p != d {
                                d_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                                changed = true;
                            }
                            continue;
                        }
                        let (sr, sg, sb, a) = match fmt {
                            TransformSrcFmt::Rgb565 => {
                                let p = u16::from_le_bytes([s_buf[off], s_buf[off + 1]]);
                                (((p >> 11) & 0x1f) as u32, ((p >> 5) & 0x3f) as u32, (p & 0x1f) as u32, 255u32)
                            }
                            TransformSrcFmt::Argb8565 => {
                                let p = u16::from_le_bytes([s_buf[off], s_buf[off + 1]]);
                                (((p >> 11) & 0x1f) as u32, ((p >> 5) & 0x3f) as u32, (p & 0x1f) as u32, s_buf[off + 2] as u32)
                            }
                            TransformSrcFmt::Argb6666 => unreachable!(),
                            TransformSrcFmt::Argb8888 => {
                                ((s_buf[off + 2] as u32) >> 3, (s_buf[off + 1] as u32) >> 2, (s_buf[off] as u32) >> 3, s_buf[off + 3] as u32)
                            }
                        };
                        if a == 0 {
                            continue;
                        }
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
}

/// `0x0000_70d4`: `sw_blend_rgb565_transform_over_rgb565(...)` (`cf = 4` @ `0x1013_de16`)
pub(super) fn sw_blend_rgb565_transform_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    sw_blend_transform_over_rgb565(uc, r0, r1, r2, r3, TransformSrcFmt::Rgb565);
}

/// `0x0000_70dc`: `sw_blend_argb8565_transform_over_rgb565(...)` (`cf = 5` @ `0x1013_de6e`)
pub(super) fn sw_blend_argb8565_transform_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    sw_blend_transform_over_rgb565(uc, r0, r1, r2, r3, TransformSrcFmt::Argb8565);
}

/// `0x0000_70e4`: `sw_blend_argb6666_transform_over_rgb565(...)` (`cf = 21` @ `0x1013_de3c`)
pub(super) fn sw_blend_argb6666_transform_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    sw_blend_transform_over_rgb565(uc, r0, r1, r2, r3, TransformSrcFmt::Argb6666);
}

/// `0x0000_70ec`: `sw_blend_argb8888_transform_over_rgb565(...)` (`cf = 27` @ `0x1013_de5e`)
pub(super) fn sw_blend_argb8888_transform_over_rgb565(
    uc: &mut Unicorn<()>,
    r0: u32,
    r1: u32,
    r2: u32,
    r3: u32,
) {
    sw_blend_transform_over_rgb565(uc, r0, r1, r2, r3, TransformSrcFmt::Argb8888);
}
