//! Premium OLED surface system: radial ambient glows, frosted glass cards,
//! multi-stop gradient arcs, AA watch hands/ticks, and parallax transitions.

#![allow(dead_code)]

use super::anim::{cos_deg_q12, sin_deg_q12};
use super::prim::{blend_rgb565, fill_circle_aa, isqrt_u32, rgb565};
use crate::hal::{FB_HEIGHT, FB_WIDTH};

/// 4×4 ordered Bayer threshold matrix (`0..=15`) for silky RGB565 dithering.
const BAYER_4X4: [u8; 16] = [
     0,  8,  2, 10,
    12,  4, 14,  6,
     3, 11,  1,  9,
    15,  7, 13,  5,
];

/// Linearly interpolates between two RGB565 colors (`t` in `0..=255`).
#[inline(always)]
pub const fn lerp_rgb565(a: u16, b: u16, t: u8) -> u16 {
    let tt = t as u32;
    let inv = 255 - tt;
    let ar = ((a >> 11) & 0x1f) as u32;
    let ag = ((a >> 5) & 0x3f) as u32;
    let ab = (a & 0x1f) as u32;
    let br = ((b >> 11) & 0x1f) as u32;
    let bg = ((b >> 5) & 0x3f) as u32;
    let bb = (b & 0x1f) as u32;
    let r = (ar * inv + br * tt + 127) / 255;
    let g = (ag * inv + bg * tt + 127) / 255;
    let bl = (ab * inv + bb * tt + 127) / 255;
    ((r << 11) | (g << 5) | bl) as u16
}

/// Ordered 4×4 Bayer-dithered RGB565 interpolation (`t` in `0..=255`) — eliminates
/// horizontal banding & subtle green/blue tint steps on dark frosted glass gradients.
#[inline(always)]
pub fn lerp_rgb565_dither(a: u16, b: u16, t: u8, x: usize, y: usize) -> u16 {
    let d = BAYER_4X4[((y & 3) << 2) | (x & 3)] as i32; // 0..=15
    let tt = t as i32;
    let inv = 255 - tt;
    // Scale to 8-bit channels first so rounding preserves neutral grays accurately.
    let ar = (((a >> 11) & 0x1f) as i32) * 255 / 31;
    let ag = (((a >> 5) & 0x3f) as i32) * 255 / 63;
    let ab = ((a & 0x1f) as i32) * 255 / 31;
    let br = (((b >> 11) & 0x1f) as i32) * 255 / 31;
    let bg = (((b >> 5) & 0x3f) as i32) * 255 / 63;
    let bb = ((b & 0x1f) as i32) * 255 / 31;
    let r8 = (ar * inv + br * tt + 127) / 255;
    let g8 = (ag * inv + bg * tt + 127) / 255;
    let b8 = (ab * inv + bb * tt + 127) / 255;
    // Quantize to 5-6-5 with Bayer offset centered around 0 (-0.5..+0.5 LSB)
    let r = ((r8 * 31 + (d - 7) * 16).clamp(0, 31 * 255)) / 255;
    let g = ((g8 * 63 + (d - 7) * 16).clamp(0, 63 * 255)) / 255;
    let bl = ((b8 * 31 + (d - 7) * 16).clamp(0, 31 * 255)) / 255;
    ((r as u16) << 11) | ((g as u16) << 5) | (bl as u16)
}

/// Dims an RGB565 pixel (`factor` in `0..=255`, `255` = unchanged, `0` = black).
#[inline(always)]
pub const fn dim_rgb565(c: u16, factor: u8) -> u16 {
    let f = factor as u32;
    let r = (((c >> 11) & 0x1f) as u32 * f + 127) / 255;
    let g = (((c >> 5) & 0x3f) as u32 * f + 127) / 255;
    let b = ((c & 0x1f) as u32 * f + 127) / 255;
    ((r << 11) | (g << 5) | b) as u16
}

/// Copies a full 466×466 RGB565 framebuffer using fast 32-bit word pairs.
#[inline(always)]
pub unsafe fn copy_fb_fast(dst: *mut u16, src: *const u16) {
    let d32 = dst as *mut u32;
    let s32 = src as *const u32;
    let words = (FB_WIDTH * FB_HEIGHT) / 2;
    for i in 0..words {
        d32.add(i).write_volatile(s32.add(i).read_volatile());
    }
}

/// Draws a silky Bayer-dithered OLED radial ambient glow centered at `(cx, cy)` fading
/// smoothly to `edge_col` with zero concentric banding (2×2 dithered bake for fast startup).
pub unsafe fn draw_radial_bg(
    fb: *mut u16,
    cx: i32,
    cy: i32,
    center_col: u16,
    edge_col: u16,
    max_r: i32,
) {
    let mr = max_r.max(1) as u32;
    let mr2 = mr * mr;
    let cr = (((center_col >> 11) & 0x1f) as i32) * 255 / 31;
    let cg = (((center_col >> 5) & 0x3f) as i32) * 255 / 63;
    let cb = ((center_col & 0x1f) as i32) * 255 / 31;
    let er = (((edge_col >> 11) & 0x1f) as i32) * 255 / 31;
    let eg = (((edge_col >> 5) & 0x3f) as i32) * 255 / 63;
    let eb = ((edge_col & 0x1f) as i32) * 255 / 31;
    for y in (0..FB_HEIGHT).step_by(2) {
        let dy = y as i32 - cy;
        let dy2 = (dy * dy) as u32;
        let row0 = fb.add(y * FB_WIDTH);
        let row1 = if y + 1 < FB_HEIGHT { fb.add((y + 1) * FB_WIDTH) } else { row0 };
        let b_row = ((y >> 1) & 3) << 2;
        for x in (0..FB_WIDTH).step_by(2) {
            let dx = x as i32 - cx;
            let d2 = (dx * dx) as u32 + dy2;
            let px = if d2 >= mr2 {
                edge_col
            } else {
                let lin = 255u32 - (d2 * 255) / mr2;
                let w = ((lin * lin) / 255) as i32;
                let d = BAYER_4X4[b_row | ((x >> 1) & 3)] as i32 - 7;
                let r8 = er + (((cr - er) * w) >> 8);
                let g8 = eg + (((cg - eg) * w) >> 8);
                let b8 = eb + (((cb - eb) * w) >> 8);
                let r = ((r8 * 31 + d * 16).clamp(0, 31 * 255)) / 255;
                let g = ((g8 * 63 + d * 16).clamp(0, 63 * 255)) / 255;
                let b = ((b8 * 31 + d * 16).clamp(0, 31 * 255)) / 255;
                ((r as u16) << 11) | ((g as u16) << 5) | (b as u16)
            };
            let pair = (px as u32) | ((px as u32) << 16);
            (row0.add(x) as *mut u32).write_volatile(pair);
            if y + 1 < FB_HEIGHT {
                (row1.add(x) as *mut u32).write_volatile(pair);
            }
        }
    }
}

/// Draws a frosted glass rounded card/pill with vertical gradient fill & 1 px specular rim.
pub unsafe fn fill_glass_card(
    fb: *mut u16,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    r: usize,
    top_col: u16,
    bot_col: u16,
    rim_alpha: u8,
) {
    if w == 0 || h == 0 {
        return;
    }
    let rr = r.min(w / 2).min(h / 2) as i32;
    let r_q8 = (rr as u32) << 8;
    let outer_q8 = r_q8 + 128;
    let inner_q8 = r_q8.saturating_sub(128);
    let rim_in_q8 = r_q8.saturating_sub(320);
    let outer2 = ((outer_q8 as u64) * (outer_q8 as u64)) >> 16;
    let inner2 = ((inner_q8 as u64) * (inner_q8 as u64)) >> 16;
    let y_end = (y + h).min(FB_HEIGHT);
    let x_end = (x + w).min(FB_WIDTH);
    let x1 = (x + w - 1) as i32;
    let y1 = (y + h - 1) as i32;
    let white = rgb565(0xff, 0xff, 0xff);
    let hm1 = (h.saturating_sub(1)).max(1) as u32;

    for yy in y..y_end {
        let row = fb.add(yy * FB_WIDTH);
        let grad_t = (((yy - y) as u32 * 255) / hm1) as u8;
        let is_top_edge = yy == y;
        let is_bot_edge = yy == y + h - 1;
        // Smooth vertical specular rim falloff (no abrupt mid-card step!)
        let rim_y = ((rim_alpha as u32 * (255 - grad_t as u32) * 2) / 3 + (rim_alpha as u32 * 255) / 3) / 255;
        let edge_a = if is_top_edge {
            rim_alpha.saturating_add(24)
        } else if is_bot_edge {
            rim_alpha / 3
        } else {
            rim_y as u8
        };

        let dy = if (yy as i32) < y as i32 + rr {
            (y as i32 + rr) - yy as i32
        } else if (yy as i32) > y1 - rr {
            yy as i32 - (y1 - rr)
        } else {
            0
        };

        if dy == 0 {
            for xx in x..x_end {
                let p = row.add(xx);
                let fill_col = lerp_rgb565_dither(top_col, bot_col, grad_t, xx, yy);
                let col = if xx == x || xx == x + w - 1 {
                    blend_rgb565(fill_col, white, edge_a)
                } else {
                    fill_col
                };
                p.write_volatile(col);
            }
            continue;
        }
        let dy2 = (dy * dy) as u64;
        for xx in x..x_end {
            let dx = if (xx as i32) < x as i32 + rr {
                (x as i32 + rr) - xx as i32
            } else if (xx as i32) > x1 - rr {
                xx as i32 - (x1 - rr)
            } else {
                0
            };
            let fill_col = lerp_rgb565_dither(top_col, bot_col, grad_t, xx, yy);
            if dx == 0 {
                let col = if is_top_edge || is_bot_edge {
                    blend_rgb565(fill_col, white, edge_a)
                } else {
                    fill_col
                };
                row.add(xx).write_volatile(col);
                continue;
            }
            let d2 = (dx * dx) as u64 + dy2;
            if d2 <= outer2 {
                let d_q8 = isqrt_u32((d2 as u32).saturating_mul(65536));
                let mut col = fill_col;
                if rim_alpha > 0 && d_q8 >= rim_in_q8 && d_q8 <= inner_q8 + 96 {
                    col = blend_rgb565(col, white, rim_y as u8);
                }
                if d2 <= inner2 {
                    row.add(xx).write_volatile(col);
                } else {
                    let cov = outer_q8.saturating_sub(d_q8).min(255) as u8;
                    if cov > 0 {
                        let p = row.add(xx);
                        p.write_volatile(blend_rgb565(p.read_volatile(), col, cov));
                    }
                }
            }
        }
    }
}

/// Draws a glossy anti-aliased circular button/well with vertical gradient & specular rim.
pub unsafe fn fill_glass_circle(
    fb: *mut u16,
    cx: i32,
    cy: i32,
    r: i32,
    top_col: u16,
    bot_col: u16,
    rim_alpha: u8,
) {
    if r <= 0 {
        return;
    }
    let rr = r as u32;
    let r_q8 = rr << 8;
    let outer_q8 = r_q8 + 128;
    let inner_q8 = r_q8.saturating_sub(128);
    let rim_in_q8 = r_q8.saturating_sub(360);
    let outer2 = ((outer_q8 as u64) * (outer_q8 as u64)) >> 16;
    let inner2 = ((inner_q8 as u64) * (inner_q8 as u64)) >> 16;
    let pad = r + 1;
    let y0 = (cy - pad).max(0);
    let y1 = (cy + pad).min(FB_HEIGHT as i32 - 1);
    let x0 = (cx - pad).max(0);
    let x1 = (cx + pad).min(FB_WIDTH as i32 - 1);
    let white = rgb565(0xff, 0xff, 0xff);
    let span = (r * 2).max(1) as u32;

    for y in y0..=y1 {
        let dy = y - cy;
        let dy2 = (dy * dy) as u64;
        let grad_t = (((dy + r).max(0) as u32 * 255) / span).min(255) as u8;
        // Smooth top-to-bottom specular rim fade (eliminates mid-circle step!)
        let rim_y = (((rim_alpha as u32 * (255 - grad_t as u32) * 2) / 3)
            + (rim_alpha as u32 * 255) / 3)
            / 255;
        let row = fb.add((y as usize) * FB_WIDTH);
        for x in x0..=x1 {
            let dx = x - cx;
            let d2 = (dx * dx) as u64 + dy2;
            if d2 > outer2 {
                continue;
            }
            let base_col = lerp_rgb565_dither(top_col, bot_col, grad_t, x as usize, y as usize);
            let d_q8 = isqrt_u32((d2 as u32).saturating_mul(65536));
            let col = if rim_alpha > 0 && d_q8 >= rim_in_q8 {
                blend_rgb565(base_col, white, rim_y as u8)
            } else {
                base_col
            };
            if d2 <= inner2 {
                row.add(x as usize).write_volatile(col);
            } else {
                let cov = outer_q8.saturating_sub(d_q8).min(255) as u8;
                if cov > 0 {
                    let p = row.add(x as usize);
                    p.write_volatile(blend_rgb565(p.read_volatile(), col, cov));
                }
            }
        }
    }
}

/// Draws a smooth multi-stop hue gradient clockwise circular arc from 12 o'clock
/// with zero overdraw and rounded endcaps.
pub unsafe fn draw_gradient_arc_aa(
    fb: *mut u16,
    cx: i32,
    cy: i32,
    radius: i32,
    thickness: i32,
    start_deg: i32,
    sweep_deg: i32,
    col_start: u16,
    col_end: u16,
) {
    if sweep_deg <= 0 || radius <= 0 || thickness <= 0 {
        return;
    }
    let sweep = sweep_deg.min(360);
    let half = (thickness / 2).max(1);
    let r_in = (radius - half).max(0);
    let r_out = radius + half;
    let ri_q8 = (r_in as u32) << 8;
    let ro_q8 = (r_out as u32) << 8;
    let ro_pad = (r_out + 1) as u32;
    let ri_in = r_in.saturating_sub(1) as u32;
    let ro_pad2 = ro_pad * ro_pad;
    let ri_in2 = ri_in * ri_in;

    let sx = sin_deg_q12(start_deg);
    let sy = -cos_deg_q12(start_deg);
    let ex = sin_deg_q12(start_deg + sweep);
    let ey = -cos_deg_q12(start_deg + sweep);
    let full = sweep >= 360;
    let reflex = sweep > 180;

    let y0 = (cy - (r_out + 1)).max(0);
    let y1 = (cy + (r_out + 1)).min(FB_HEIGHT as i32 - 1);
    let w_max = FB_WIDTH as i32 - 1;
    for y in y0..=y1 {
        let dy = y - cy;
        let dy2 = (dy * dy) as u32;
        if dy2 > ro_pad2 {
            continue;
        }
        // Subtle top->bottom + left->right perceptual gradient along the ring
        let x_out = isqrt_u32(ro_pad2 - dy2) as i32;
        let row = fb.add((y as usize) * FB_WIDTH);
        let spans: [(i32, i32); 2] = if dy2 < ri_in2 {
            let x_in = isqrt_u32(ri_in2 - dy2) as i32;
            [(cx - x_out, cx - x_in), (cx + x_in, cx + x_out)]
        } else {
            [(cx - x_out, cx + x_out), (1, 0)]
        };
        for &(sx0, sx1) in &spans {
            if sx0 > sx1 {
                continue;
            }
            let x0 = sx0.max(0);
            let x1 = sx1.min(w_max);
            for x in x0..=x1 {
                let dx = x - cx;
                if !full {
                    let c_start = sx * dy - sy * dx;
                    let c_end = ex * dy - ey * dx;
                    let inside = if reflex {
                        c_start >= 0 || c_end <= 0
                    } else {
                        c_start >= 0 && c_end <= 0
                    };
                    if !inside {
                        continue;
                    }
                }
                let d2 = (dx * dx) as u32 + dy2;
                if d2 > ro_pad2 || d2 < ri_in2 {
                    continue;
                }
                let d_q8 = isqrt_u32(d2.min(65534) << 16);
                let outer_cov = if d_q8 <= ro_q8.saturating_sub(128) {
                    255
                } else if d_q8 >= ro_q8 + 128 {
                    0
                } else {
                    (ro_q8 + 128 - d_q8).min(255)
                };
                let inner_cov = if d_q8 >= ri_q8 + 128 {
                    255
                } else if d_q8 <= ri_q8.saturating_sub(128) {
                    0
                } else {
                    (d_q8 + 128 - ri_q8).min(255)
                };
                let cov = outer_cov.min(inner_cov) as u8;
                if cov == 0 {
                    continue;
                }
                // Fast diagonal perceptual gradient blend (top-left -> bottom-right)
                let gt = (((dx + dy + r_out * 2).max(0) as u32 * 255) / ((r_out * 4).max(1) as u32))
                    .min(255) as u8;
                let color = lerp_rgb565(col_start, col_end, gt);
                if cov == 255 {
                    row.add(x as usize).write_volatile(color);
                } else {
                    let p = row.add(x as usize);
                    p.write_volatile(blend_rgb565(p.read_volatile(), color, cov));
                }
            }
        }
    }
    if !full {
        let scx = cx + ((radius * sx) >> 12);
        let scy = cy + ((radius * sy) >> 12);
        let ecx = cx + ((radius * ex) >> 12);
        let ecy = cy + ((radius * ey) >> 12);
        let gt_s = ((((scx - cx) + (scy - cy) + r_out * 2).max(0) as u32 * 255) / ((r_out * 4).max(1) as u32)).min(255) as u8;
        let gt_e = ((((ecx - cx) + (ecy - cy) + r_out * 2).max(0) as u32 * 255) / ((r_out * 4).max(1) as u32)).min(255) as u8;
        fill_circle_aa(fb, scx, scy, half, lerp_rgb565(col_start, col_end, gt_s));
        fill_circle_aa(fb, ecx, ecy, half, lerp_rgb565(col_start, col_end, gt_e));
    }
}

/// Draws a smooth anti-aliased line segment with rounded endcaps (for analog watch hands & ticks).
pub unsafe fn draw_line_aa(
    fb: *mut u16,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    thickness: i32,
    color: u16,
) {
    let half_q8 = ((thickness.max(1) as u32) << 7) as i32; // thickness/2 in Q8
    let outer_q8 = half_q8 + 140;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    let pad = thickness / 2 + 2;
    let min_x = x0.min(x1).saturating_sub(pad).max(0);
    let max_x = x0.max(x1).saturating_add(pad).min(FB_WIDTH as i32 - 1);
    let min_y = y0.min(y1).saturating_sub(pad).max(0);
    let max_y = y0.max(y1).saturating_add(pad).min(FB_HEIGHT as i32 - 1);
    if len2 == 0 {
        fill_circle_aa(fb, x0, y0, (thickness / 2).max(1), color);
        return;
    }
    let outer2_px = ((outer_q8 as i64 * outer_q8 as i64) >> 16) as i32;
    for py in min_y..=max_y {
        let row = fb.add((py as usize) * FB_WIDTH);
        let vy = py - y0;
        for px in min_x..=max_x {
            let vx = px - x0;
            let dot = vx * dx + vy * dy;
            let (cx_p, cy_p) = if dot <= 0 {
                (x0, y0)
            } else if dot >= len2 {
                (x1, y1)
            } else {
                // Project onto segment in integer math
                (x0 + ((dot as i64 * dx as i64) / len2 as i64) as i32,
                 y0 + ((dot as i64 * dy as i64) / len2 as i64) as i32)
            };
            let ex = px - cx_p;
            let ey = py - cy_p;
            let d2 = ex * ex + ey * ey;
            if d2 > outer2_px {
                continue;
            }
            let d_q8 = isqrt_u32((d2 as u32).saturating_mul(65536)) as i32;
            let cov = (outer_q8 - d_q8).clamp(0, 255) as u8;
            if cov == 255 {
                row.add(px as usize).write_volatile(color);
            } else if cov > 0 {
                let p = row.add(px as usize);
                p.write_volatile(blend_rgb565(p.read_volatile(), color, cov));
            }
        }
    }
}

/// Draws a precision 60-tick analog bezel ring (bolder every 5th tick).
pub unsafe fn draw_dial_ticks_aa(
    fb: *mut u16,
    cx: i32,
    cy: i32,
    r_outer: i32,
    major_len: i32,
    minor_len: i32,
    major_col: u16,
    minor_col: u16,
) {
    for i in 0..60 {
        let deg = i * 6;
        let is_major = i % 5 == 0;
        let is_cardinal = i % 15 == 0;
        let len = if is_major { major_len } else { minor_len };
        let r_in = r_outer - len;
        let s = sin_deg_q12(deg);
        let c = -cos_deg_q12(deg);
        let x0 = cx + ((r_in * s) >> 12);
        let y0 = cy + ((r_in * c) >> 12);
        let x1 = cx + ((r_outer * s) >> 12);
        let y1 = cy + ((r_outer * c) >> 12);
        let thick = if is_cardinal { 4 } else if is_major { 3 } else { 2 };
        draw_line_aa(fb, x0, y0, x1, y1, thick, if is_major { major_col } else { minor_col });
    }
}

/// Parallax horizontal transition compositor: the incoming screen (`next`) glides cleanly
/// over a gently dimmed outgoing screen (`prev`) translating at ~45% speed for real depth!
pub unsafe fn blit_slide_parallax(
    dst: *mut u16,
    prev: *const u16,
    next: *const u16,
    slide_x: i32,
) {
    let w = FB_WIDTH as i32;
    let sx = slide_x.clamp(-w, w);
    if sx == 0 {
        copy_fb_fast(dst, next);
        return;
    }
    let sx_aligned = sx & !1;
    // Outgoing screen drifts subtly opposite to incoming (~45% speed) & dims as next covers it
    let progress = ((w - sx.abs()).clamp(0, w) * 255) / w;
    let prev_dim = (255 - ((progress * 120) / 255)).clamp(120, 255) as u8;
    let prev_shift = (if sx > 0 { -((w - sx) * 45 / 100) } else { (w + sx) * 45 / 100 }) & !1;

    for y in 0..FB_HEIGHT {
        let off = y * FB_WIDTH;
        let drow = dst.add(off);
        let prow = prev.add(off);
        let nrow = next.add(off);
        for x in 0..w {
            let nx = x - sx_aligned;
            let px = if (0..w).contains(&nx) {
                if nx < 3 && sx_aligned > 0 {
                    dim_rgb565(nrow.add(nx as usize).read_volatile(), 180)
                } else if nx >= w - 3 && sx_aligned < 0 {
                    dim_rgb565(nrow.add(nx as usize).read_volatile(), 180)
                } else {
                    nrow.add(nx as usize).read_volatile()
                }
            } else {
                let px_i = x - prev_shift;
                if (0..w).contains(&px_i) {
                    dim_rgb565(prow.add(px_i as usize).read_volatile(), prev_dim)
                } else {
                    0
                }
            };
            drow.add(x as usize).write_volatile(px);
        }
    }
}
