//! RGB565 color math, fast integer sqrt & SDF anti-aliased 2D primitives.

#![allow(dead_code)]

use crate::hal::{FB_HEIGHT, FB_WIDTH};

#[inline(always)]
pub const fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) & 0xf8) << 8) | (((g as u16) & 0xfc) << 3) | ((b as u16) >> 3)
}

/// Alpha-blends `fg` over RGB565 `bg` using `alpha` in `0..=255`.
#[inline(always)]
pub const fn blend_rgb565(bg: u16, fg: u16, alpha: u8) -> u16 {
    let a = alpha as u32;
    let inv = 255 - a;
    let sr = ((fg >> 11) & 0x1f) as u32;
    let sg = ((fg >> 5) & 0x3f) as u32;
    let sb = (fg & 0x1f) as u32;
    let dr = ((bg >> 11) & 0x1f) as u32;
    let dg = ((bg >> 5) & 0x3f) as u32;
    let db = (bg & 0x1f) as u32;
    let r = (sr * a + dr * inv + 127) / 255;
    let g = (sg * a + dg * inv + 127) / 255;
    let b = (sb * a + db * inv + 127) / 255;
    ((r << 11) | (g << 5) | b) as u16
}

/// Fast integer square root (`floor(sqrt(n))`) for `#![no_std]` SDF anti-aliasing.
#[inline(always)]
pub const fn isqrt_u32(mut n: u32) -> u32 {
    if n < 2 {
        return n;
    }
    let mut bit = 1u32 << 30;
    while bit > n {
        bit >>= 2;
    }
    let mut res = 0u32;
    while bit != 0 {
        if n >= res + bit {
            n -= res + bit;
            res = (res >> 1) + bit;
        } else {
            res >>= 1;
        }
        bit >>= 2;
    }
    res
}

#[inline(always)]
pub unsafe fn put_px(fb: *mut u16, x: usize, y: usize, color: u16) {
    if x < FB_WIDTH && y < FB_HEIGHT {
        fb.add(y * FB_WIDTH + x).write_volatile(color);
    }
}

pub unsafe fn fill_rect(fb: *mut u16, x: usize, y: usize, w: usize, h: usize, color: u16) {
    let x1 = (x + w).min(FB_WIDTH);
    let y1 = (y + h).min(FB_HEIGHT);
    for yy in y..y1 {
        let row = fb.add(yy * FB_WIDTH);
        for xx in x..x1 {
            row.add(xx).write_volatile(color);
        }
    }
}

pub unsafe fn fill_circle(fb: *mut u16, cx: i32, cy: i32, r: i32, color: u16) {
    let r2 = r * r;
    let y0 = (cy - r).max(0);
    let y1 = (cy + r).min(FB_HEIGHT as i32 - 1);
    let x0 = (cx - r).max(0);
    let x1 = (cx + r).min(FB_WIDTH as i32 - 1);
    for y in y0..=y1 {
        let dy = y - cy;
        let dy2 = dy * dy;
        let row = fb.add((y as usize) * FB_WIDTH);
        for x in x0..=x1 {
            let dx = x - cx;
            if dx * dx + dy2 <= r2 {
                row.add(x as usize).write_volatile(color);
            }
        }
    }
}

/// Draws an anti-aliased filled disk using 1 px SDF edge coverage.
pub unsafe fn fill_circle_aa(fb: *mut u16, cx: i32, cy: i32, r: i32, color: u16) {
    if r <= 0 {
        return;
    }
    let r_q8 = (r as u32) << 8;
    let outer_q8 = r_q8 + 128;
    let inner_q8 = r_q8.saturating_sub(128);
    let outer2 = ((outer_q8 as u64) * (outer_q8 as u64)) >> 16;
    let inner2 = ((inner_q8 as u64) * (inner_q8 as u64)) >> 16;
    let pad = r + 1;
    let y0 = (cy - pad).max(0);
    let y1 = (cy + pad).min(FB_HEIGHT as i32 - 1);
    let x0 = (cx - pad).max(0);
    let x1 = (cx + pad).min(FB_WIDTH as i32 - 1);
    for y in y0..=y1 {
        let dy = y - cy;
        let dy2 = (dy * dy) as u64;
        let row = fb.add((y as usize) * FB_WIDTH);
        for x in x0..=x1 {
            let dx = x - cx;
            let d2 = (dx * dx) as u64 + dy2;
            if d2 <= inner2 {
                row.add(x as usize).write_volatile(color);
            } else if d2 <= outer2 {
                let d_q8 = isqrt_u32(((d2 as u32) << 16).min(u32::MAX));
                let cov = outer_q8.saturating_sub(d_q8).min(255) as u8;
                if cov > 0 {
                    let p = row.add(x as usize);
                    p.write_volatile(blend_rgb565(p.read_volatile(), color, cov));
                }
            }
        }
    }
}

/// Draws an anti-aliased rounded rectangle using SDF corner coverage.
pub unsafe fn fill_round_rect_aa(
    fb: *mut u16,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    r: usize,
    color: u16,
) {
    if w == 0 || h == 0 {
        return;
    }
    let rr = r.min(w / 2).min(h / 2) as i32;
    let r_q8 = (rr as u32) << 8;
    let outer_q8 = r_q8 + 128;
    let inner_q8 = r_q8.saturating_sub(128);
    let outer2 = ((outer_q8 as u64) * (outer_q8 as u64)) >> 16;
    let inner2 = ((inner_q8 as u64) * (inner_q8 as u64)) >> 16;
    let y_end = (y + h).min(FB_HEIGHT);
    let x_end = (x + w).min(FB_WIDTH);
    let x1 = (x + w - 1) as i32;
    let y1 = (y + h - 1) as i32;
    for yy in y..y_end {
        let row = fb.add(yy * FB_WIDTH);
        let dy = if (yy as i32) < y as i32 + rr {
            (y as i32 + rr) - yy as i32
        } else if (yy as i32) > y1 - rr {
            yy as i32 - (y1 - rr)
        } else {
            0
        };
        if dy == 0 {
            for xx in x..x_end {
                row.add(xx).write_volatile(color);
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
            if dx == 0 {
                row.add(xx).write_volatile(color);
                continue;
            }
            let d2 = (dx * dx) as u64 + dy2;
            if d2 <= inner2 {
                row.add(xx).write_volatile(color);
            } else if d2 <= outer2 {
                let d_q8 = isqrt_u32((d2 as u32).saturating_mul(65536));
                let cov = outer_q8.saturating_sub(d_q8).min(255) as u8;
                if cov > 0 {
                    let p = row.add(xx);
                    p.write_volatile(blend_rgb565(p.read_volatile(), color, cov));
                }
            }
        }
    }
}

/// Draws a fast single-pass anti-aliased ring (`r_inner..=r_outer`) by scanning only the
/// left & right chord spans on each row.
pub unsafe fn draw_ring_aa(
    fb: *mut u16,
    cx: i32,
    cy: i32,
    r_inner: i32,
    r_outer: i32,
    color: u16,
) {
    let ri = r_inner.max(0);
    let ro = r_outer.max(1);
    let ri_q8 = (ri as u32) << 8;
    let ro_q8 = (ro as u32) << 8;
    let ro_pad = (ro + 1) as u32;
    let ri_in = ri.saturating_sub(1) as u32;
    let ro_pad2 = ro_pad * ro_pad;
    let ri_in2 = ri_in * ri_in;
    let y0 = (cy - (ro + 1)).max(0);
    let y1 = (cy + (ro + 1)).min(FB_HEIGHT as i32 - 1);
    let w_max = FB_WIDTH as i32 - 1;

    for y in y0..=y1 {
        let dy = y - cy;
        let dy2 = (dy * dy) as u32;
        if dy2 > ro_pad2 {
            continue;
        }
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
                if cov == 255 {
                    row.add(x as usize).write_volatile(color);
                } else if cov > 0 {
                    let p = row.add(x as usize);
                    p.write_volatile(blend_rgb565(p.read_volatile(), color, cov));
                }
            }
        }
    }
}
