//! Clean-room fixed-point animation, easing & radial-arc engine for `krono-os`.
//! Uses integer Q12 (`0..=4096`) math and zero heap allocations for fluid 60 FPS motion.

#![allow(dead_code)]

use crate::hal::{FB_HEIGHT, FB_WIDTH};

pub const Q12_ONE: i32 = 4096;

/// Quarter-wave `sin(theta)` lookup table in Q12 (`0..=4096`) for `0°..=90°` (step 3°, 31 entries).
const SIN_LUT_Q12: [i32; 31] = [
       0,  214,  428,  641,  852, 1060, 1266, 1468, 1666, 1859,
    2048, 2231, 2408, 2578, 2741, 2896, 3044, 3183, 3314, 3435,
    3547, 3650, 3742, 3824, 3896, 3956, 4006, 4045, 4073, 4090,
    4096,
];

/// Returns `sin(deg)` in Q12 (`-4096..=4096`) with linear interpolation between 3° samples.
pub fn sin_deg_q12(deg: i32) -> i32 {
    let mut a = deg % 360;
    if a < 0 {
        a += 360;
    }
    let (quad, local) = (a / 90, a % 90);
    let idx = match quad {
        0 | 2 => local,
        _ => 90 - local,
    };
    let i0 = (idx / 3) as usize;
    let frac = idx % 3;
    let v0 = SIN_LUT_Q12[i0];
    let v = if i0 < 30 {
        v0 + ((SIN_LUT_Q12[i0 + 1] - v0) * frac) / 3
    } else {
        v0
    };
    if quad >= 2 { -v } else { v }
}

/// Returns `cos(deg)` in Q12 (`-4096..=4096`).
#[inline(always)]
pub fn cos_deg_q12(deg: i32) -> i32 {
    sin_deg_q12(deg + 90)
}

/// Cubic ease-out (`t` in `0..=4096` -> `0..=4096`): fast start, velvety settle.
pub fn ease_out_cubic(t: i32) -> i32 {
    let tc = t.clamp(0, Q12_ONE);
    let inv = Q12_ONE - tc;
    let sq = (inv * inv) >> 12;
    let cu = (sq * inv) >> 12;
    Q12_ONE - cu
}

/// Quadratic ease-in-out (`t` in `0..=4096` -> `0..=4096`).
pub fn ease_in_out_quad(t: i32) -> i32 {
    let tc = t.clamp(0, Q12_ONE);
    if tc < Q12_ONE / 2 {
        (2 * tc * tc) >> 12
    } else {
        let inv = Q12_ONE - tc;
        Q12_ONE - ((2 * inv * inv) >> 12)
    }
}

/// Springy ease-out with subtle overshoot (c1 = 1.70158 in Q12 ≈ 6970).
pub fn ease_out_back(t: i32) -> i32 {
    let tc = t.clamp(0, Q12_ONE);
    let inv = tc - Q12_ONE;
    let inv2 = (inv * inv) >> 12;
    let inv3 = (inv2 * inv) >> 12;
    // 1 + (c1 + 1) * (t - 1)^3 + c1 * (t - 1)^2
    let c1 = 6970i32;
    let c3 = c1 + Q12_ONE;
    Q12_ONE + ((c3 * inv3) >> 12) + ((c1 * inv2) >> 12)
}

/// Reusable fixed-point tween driving smooth UI properties (positions, bars, arcs, pulses).
#[derive(Clone, Copy)]
pub struct Tween {
    pub from: i32,
    pub to: i32,
    pub elapsed_ms: u32,
    pub duration_ms: u32,
}

impl Tween {
    pub const fn new(val: i32) -> Self {
        Self {
            from: val,
            to: val,
            elapsed_ms: 0,
            duration_ms: 0,
        }
    }

    pub fn snap(&mut self, val: i32) {
        self.from = val;
        self.to = val;
        self.elapsed_ms = 0;
        self.duration_ms = 0;
    }

    pub fn start_to(&mut self, target: i32, duration_ms: u32) {
        let cur = self.value();
        self.from = cur;
        self.to = target;
        self.elapsed_ms = 0;
        self.duration_ms = duration_ms.max(1);
    }

    pub fn tick(&mut self, dt_ms: u32) {
        if self.elapsed_ms < self.duration_ms {
            self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms).min(self.duration_ms);
        }
    }

    #[inline(always)]
    pub fn done(&self) -> bool {
        self.elapsed_ms >= self.duration_ms
    }

    pub fn value(&self) -> i32 {
        if self.done() || self.duration_ms == 0 {
            return self.to;
        }
        let t = ((self.elapsed_ms as i64 * Q12_ONE as i64) / self.duration_ms as i64) as i32;
        let e = ease_out_cubic(t);
        self.from + (((self.to - self.from) as i64 * e as i64) >> 12) as i32
    }

    pub fn value_spring(&self) -> i32 {
        if self.done() || self.duration_ms == 0 {
            return self.to;
        }
        let t = ((self.elapsed_ms as i64 * Q12_ONE as i64) / self.duration_ms as i64) as i32;
        let e = ease_out_back(t);
        self.from + (((self.to - self.from) as i64 * e as i64) >> 12) as i32
    }
}

/// Draws a fast single-pass anti-aliased clockwise circular arc from 12 o'clock
/// (`0° = top, 90° = right`) using chord-span scanning (~40× faster, zero overdraw).
pub unsafe fn draw_arc_deg_aa(
    fb: *mut u16,
    cx: i32,
    cy: i32,
    radius: i32,
    thickness: i32,
    start_deg: i32,
    sweep_deg: i32,
    color: u16,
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

    // Clockwise unit vectors u(a) = (sin(a), -cos(a)) in Q12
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
        let x_out = crate::hal::isqrt_u32(ro_pad2 - dy2) as i32;
        let row = fb.add((y as usize) * FB_WIDTH);
        let spans: [(i32, i32); 2] = if dy2 < ri_in2 {
            let x_in = crate::hal::isqrt_u32(ri_in2 - dy2) as i32;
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
                let d_q8 = crate::hal::isqrt_u32(d2.min(65534) << 16);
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
                    p.write_volatile(crate::hal::blend_rgb565(p.read_volatile(), color, cov));
                }
            }
        }
    }
    if !full {
        let cap_r = half;
        let scx = cx + ((radius * sx) >> 12);
        let scy = cy + ((radius * sy) >> 12);
        let ecx = cx + ((radius * ex) >> 12);
        let ecy = cy + ((radius * ey) >> 12);
        crate::hal::fill_circle_aa(fb, scx, scy, cap_r, color);
        crate::hal::fill_circle_aa(fb, ecx, ecy, cap_r, color);
    }
}

/// Draws a smooth clockwise circular arc starting from 12 o'clock (`0° = top, 90° = right`).
pub unsafe fn draw_arc_deg(
    fb: *mut u16,
    cx: i32,
    cy: i32,
    radius: i32,
    thickness: i32,
    start_deg: i32,
    sweep_deg: i32,
    color: u16,
) {
    if sweep_deg <= 0 || radius <= 0 || thickness <= 0 {
        return;
    }
    let sweep = sweep_deg.min(360);
    let half = thickness / 2;
    let steps = (sweep * 2).max(4);
    for s in 0..=steps {
        let deg = start_deg + (sweep * s) / steps;
        // 0° at top (0, -r), clockwise: x = cx + r*sin, y = cy - r*cos
        let px = cx + ((radius * sin_deg_q12(deg)) >> 12);
        let py = cy - ((radius * cos_deg_q12(deg)) >> 12);
        let y0 = (py - half).max(0);
        let y1 = (py + half).min(FB_HEIGHT as i32 - 1);
        let x0 = (px - half).max(0);
        let x1 = (px + half).min(FB_WIDTH as i32 - 1);
        for y in y0..=y1 {
            let row = fb.add((y as usize) * FB_WIDTH);
            for x in x0..=x1 {
                row.add(x as usize).write_volatile(color);
            }
        }
    }
}

/// Composites two 466x466 RGB565 buffers side-by-side with horizontal slide offset `slide_x`
/// (`0` = fully `next`, `-466` = sliding in from right, `+466` = sliding in from left).
pub unsafe fn blit_slide_horizontal(
    dst: *mut u16,
    prev: *const u16,
    next: *const u16,
    slide_x: i32,
) {
    let sx = slide_x.clamp(-(FB_WIDTH as i32), FB_WIDTH as i32);
    if sx == 0 {
        for i in 0..(FB_WIDTH * FB_HEIGHT) {
            dst.add(i).write_volatile(next.add(i).read_volatile());
        }
        return;
    }
    let w = FB_WIDTH as i32;
    let sx = sx & !1; // align to 2px boundary for fast u32 pair copies
    let dst32 = dst as *mut u32;
    let prev32 = prev as *const u32;
    let next32 = next as *const u32;
    let w32 = (FB_WIDTH / 2) as i32;
    let sx32 = sx / 2;
    for y in 0..FB_HEIGHT {
        let off = y * (FB_WIDTH / 2);
        let drow = dst32.add(off);
        let prow = prev32.add(off);
        let nrow = next32.add(off);
        for x in 0..w32 {
            let nx = x - sx32;
            let px = if (0..w32).contains(&nx) {
                nrow.add(nx as usize).read_volatile()
            } else {
                let px_i = if sx32 > 0 { x - sx32 + w32 } else { x - sx32 - w32 };
                if (0..w32).contains(&px_i) {
                    prow.add(px_i as usize).read_volatile()
                } else {
                    0
                }
            };
            drow.add(x as usize).write_volatile(px);
        }
    }
    let _ = w;
}
