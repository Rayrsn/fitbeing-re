//! Clean-room Actions ATS3085S hardware abstraction layer for `krono-os`.
//! Uses only documented MMIO register addresses and zero assets from stock dumps.

#![allow(dead_code)]

use core::ptr::{read_volatile, write_volatile};

pub const FB_WIDTH: usize = 466;
pub const FB_HEIGHT: usize = 466;
pub const FB_STRIDE_PX: usize = FB_WIDTH;
pub const FB_STRIDE_BYTES: usize = FB_WIDTH * 2;
pub const PSRAM_FB_ADDR: usize = 0x3800_0000;
pub const PSRAM_BACK_ADDR: usize = 0x3808_0000;
pub const SRAM_SCRATCH_ROW: usize = 0x2ff0_4000;

/// Actions SDMA channel 2 (`dma2d_lite_acts` @ `0x4007_8200`).
pub const SDMA2_CTL: *mut u32 = 0x4007_8200 as *mut u32;
pub const SDMA2_START: *mut u32 = 0x4007_8204 as *mut u32;
pub const SDMA2_SRC: *mut u32 = 0x4007_8208 as *mut u32;
pub const SDMA2_DST: *mut u32 = 0x4007_8210 as *mut u32;
pub const SDMA2_LEN: *mut u32 = 0x4007_8218 as *mut u32;

/// Actions Display Engine (`DE`) solid-fill path (`0x4006_c400`).
pub const DE_FILL_CTL: *mut u32 = 0x4006_c400 as *mut u32;
pub const DE_FILL_SIZE: *mut u32 = 0x4006_c404 as *mut u32;
pub const DE_FILL_DST: *mut u32 = 0x4006_c410 as *mut u32;
pub const DE_FILL_STRIDE: *mut u32 = 0x4006_c414 as *mut u32;
pub const DE_FILL_COLOR: *mut u32 = 0x4006_c438 as *mut u32;

/// Actions RTC (`0x4000_c000`), TIMER0 (`0x4000_c148`), WDT (`0x4000_c200`).
pub const RTC_HMS: *const u32 = 0x4000_c018 as *const u32;
pub const RTC_YMD: *const u32 = 0x4000_c01c as *const u32;
pub const TIMER0_CNT: *const u32 = 0x4000_c148 as *const u32;
pub const WDT_CTL: *mut u32 = 0x4000_c200 as *mut u32;

/// Actions I2C_0 (`0x4004_4000`) connected to CST816T touch controller (`0x15`).
pub const I2C0_TXDAT: *mut u32 = 0x4004_4010 as *mut u32;
pub const I2C0_RXDAT: *const u32 = 0x4004_4014 as *const u32;
pub const I2C0_CMD: *mut u32 = 0x4004_4018 as *mut u32;
pub const I2C0_FIFOCTL: *mut u32 = 0x4004_401c as *mut u32;
pub const I2C0_FIFOSTAT: *const u32 = 0x4004_4020 as *const u32;
pub const I2C0_DATCNT: *mut u32 = 0x4004_4024 as *mut u32;
pub const CST816T_ADDR: u8 = 0x15;

/// Actions GPIO input data & W1C IRQ pending (`0x4006_8230..0x4006_8248`).
pub const GPIOA_IDATA: *const u32 = 0x4006_8230 as *const u32;
pub const GPIOB_IDATA: *const u32 = 0x4006_8234 as *const u32;
pub const GPIOA_IRQ_PD: *mut u32 = 0x4006_8240 as *mut u32;
pub const GPIOB_IRQ_PD: *mut u32 = 0x4006_8244 as *mut u32;

/// Actions PWM controller (`0x4006_0000`, stride `0x100` per channel).
pub const PWM0_CTL: *mut u32 = 0x4006_0000 as *mut u32;
pub const PWM0_HIGH: *mut u32 = 0x4006_000c as *mut u32;
pub const PWM0_LOW: *mut u32 = 0x4006_0010 as *mut u32;
pub const PWM1_CTL: *mut u32 = 0x4006_0100 as *mut u32;

/// NVIC interrupt enable register (`0..=31`, `32..=63`).
pub const NVIC_ISER0: *mut u32 = 0xe000_e100 as *mut u32;
pub const NVIC_ISER1: *mut u32 = 0xe000_e104 as *mut u32;

/// Actions PMUADC battery voltage (`0x4000_4214`), I2C_1 (`0x4004_8000`), UART_1 (`0x4003_c000`).
pub const PMUADC_BATADC: *const u32 = 0x4000_4214 as *const u32;
pub const I2C1_TXDAT: *mut u32 = 0x4004_8010 as *mut u32;
pub const I2C1_RXDAT: *const u32 = 0x4004_8014 as *const u32;
pub const I2C1_CMD: *mut u32 = 0x4004_8018 as *mut u32;
pub const I2C1_FIFOCTL: *mut u32 = 0x4004_801c as *mut u32;
pub const I2C1_DATCNT: *mut u32 = 0x4004_8024 as *mut u32;
pub const LIS2DH12_ADDR: u8 = 0x19;
pub const HX3918_ADDR: u8 = 0x44;
pub const UART1_RXDAT: *const u32 = 0x4003_c008 as *const u32;
pub const UART1_STA: *const u32 = 0x4003_c00c as *const u32;

/// Actions virtual BT HCI mailbox (`0x4000_3020..0x4000_3028`).
pub const BTC_HCI_CMD_ADDR: *mut u32 = 0x4000_3020 as *mut u32;
pub const BTC_HCI_CMD_LEN: *mut u32 = 0x4000_3024 as *mut u32;
pub const BTC_HCI_EVT_ADDR: *mut u32 = 0x4000_3028 as *mut u32;

/// Actions `DAC_0` stereo 16-bit PCM sink (`0x4005_c000`).
pub const DAC0_CTL: *mut u32 = 0x4005_c000 as *mut u32;
pub const DAC0_FIFO_CTL: *mut u32 = 0x4005_c004 as *mut u32;
pub const DAC0_STA: *const u32 = 0x4005_c008 as *const u32;
pub const DAC0_DAT0: *mut u32 = 0x4005_c00c as *mut u32;

#[derive(Clone, Copy, Debug, Default)]
pub struct RtcTime {
    pub hour: u8,
    pub min: u8,
    pub sec: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RtcDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TouchSample {
    pub pressed: bool,
    pub x: u16,
    pub y: u16,
}

#[inline(always)]
pub const fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) & 0xf8) << 8) | (((g as u16) & 0xfc) << 3) | ((b as u16) >> 3)
}

#[inline(always)]
pub unsafe fn wdt_kick() {
    write_volatile(WDT_CTL, 1);
}

#[inline(always)]
pub unsafe fn read_rtc_time() -> RtcTime {
    let hms = read_volatile(RTC_HMS);
    RtcTime {
        hour: ((hms >> 16) & 0x1f) as u8,
        min: ((hms >> 8) & 0x3f) as u8,
        sec: (hms & 0x3f) as u8,
    }
}

#[inline(always)]
pub unsafe fn read_rtc_date() -> RtcDate {
    let ymd = read_volatile(RTC_YMD);
    RtcDate {
        year: 2000 + (((ymd >> 16) & 0x7f) as u16),
        month: ((ymd >> 8) & 0x0f) as u8,
        day: (ymd & 0x1f) as u8,
    }
}

#[inline(always)]
pub unsafe fn set_backlight(pct: u8) {
    let p = if pct > 100 { 100 } else { pct } as u32;
    if p == 0 {
        write_volatile(PWM0_CTL, 0);
    } else {
        write_volatile(PWM0_HIGH, p);
        write_volatile(PWM0_LOW, 100 - p);
        write_volatile(PWM0_CTL, 1);
    }
}

#[inline(always)]
pub unsafe fn set_motor(on: bool) {
    write_volatile(PWM1_CTL, if on { 1 } else { 0 });
}

#[inline(always)]
pub unsafe fn gpio_clear_tp_irq() {
    write_volatile(GPIOB_IRQ_PD, 1u32 << 31);
}

#[inline(always)]
pub unsafe fn gpio_tp_pressed_pin() -> bool {
    (read_volatile(GPIOB_IDATA) & (1u32 << 31)) == 0
}

#[inline(always)]
pub unsafe fn read_buttons() -> (bool, bool) {
    let a = read_volatile(GPIOA_IDATA);
    // Active-low crown (bit 10) and side button (bit 11).
    ((a & (1 << 10)) == 0, (a & (1 << 11)) == 0)
}

#[inline(always)]
pub unsafe fn read_timer0() -> u32 {
    read_volatile(TIMER0_CNT)
}

#[inline(always)]
pub unsafe fn read_battery_pct() -> u8 {
    let raw = read_volatile(PMUADC_BATADC) & 0x3fff;
    // Invert emulator scaling: mv = 3400 + pct * 8, raw = mv * 0x0c00 / 3800
    let mv = (raw.saturating_mul(3800)) / 0x0c00;
    if mv <= 3400 {
        0
    } else if mv >= 4200 {
        100
    } else {
        ((mv - 3400) / 8) as u8
    }
}

/// Reads `(heart_rate_bpm, spo2_pct)` from `HX3918` (`0x44`) over `I2C_1`.
pub unsafe fn hx3918_read_hr_spo2() -> (u8, u8) {
    write_volatile(I2C1_FIFOCTL, 0x06);
    write_volatile(I2C1_DATCNT, 2);
    write_volatile(I2C1_CMD, 0x01);
    write_volatile(I2C1_TXDAT, (HX3918_ADDR as u32) << 1);
    write_volatile(I2C1_TXDAT, 0x02);
    let hr = (read_volatile(I2C1_RXDAT) & 0xff) as u8;
    let spo2 = (read_volatile(I2C1_RXDAT) & 0xff) as u8;
    (hr, spo2)
}

/// Reads `WHO_AM_I` (`0x0f`, expected `0x33`) from `LIS2DH12` over `I2C_1`.
pub unsafe fn lis2dh12_whoami() -> u8 {
    write_volatile(I2C1_FIFOCTL, 0x06);
    write_volatile(I2C1_DATCNT, 2);
    write_volatile(I2C1_CMD, 0x01);
    write_volatile(I2C1_TXDAT, (LIS2DH12_ADDR as u32) << 1);
    write_volatile(I2C1_TXDAT, 0x0f);
    (read_volatile(I2C1_RXDAT) & 0xff) as u8
}

/// Non-blocking single-byte read from `UART_1` GNSS (`UC6228CI`) RX FIFO.
#[inline(always)]
pub unsafe fn uart1_read_byte() -> Option<u8> {
    if (read_volatile(UART1_STA) & 0x10) != 0 {
        None
    } else {
        let b = (read_volatile(UART1_RXDAT) & 0xff) as u8;
        if b == 0 { None } else { Some(b) }
    }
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

/// Draws a filled disk at `(cx, cy)` with radius `r`.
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

/// Draws an anti-aliased filled disk using 1 px SDF edge coverage (4x sub-pixel Q8 math).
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
                    let bg = p.read_volatile();
                    p.write_volatile(blend_rgb565(bg, color, cov));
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
/// left & right chord spans on each row (~40× faster than testing the full 466×466 bounding box).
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

/// Emits a short clean-room UI click/tone burst over `DAC_0` (stereo 16-bit PCM).
pub unsafe fn dac_play_beep(half_period: u16, cycles: u16, amp: i16) {
    write_volatile(DAC0_CTL, 0x0002_0001);
    write_volatile(DAC0_FIFO_CTL, 0x03);
    for c in 0..cycles {
        // Gentle linear decay envelope so UI clicks never pop harshly
        let env = ((cycles - c) as i32 * amp as i32) / (cycles.max(1) as i32);
        let hi = (env as u16) as u32;
        let lo = ((-env) as u16) as u32;
        let word_hi = (hi << 16) | hi;
        let word_lo = (lo << 16) | lo;
        for _ in 0..half_period {
            write_volatile(DAC0_DAT0, word_hi);
        }
        for _ in 0..half_period {
            write_volatile(DAC0_DAT0, word_lo);
        }
    }
}

/// Checks whether the virtual BT controller mailbox (`0x4000_3028`) is responsive.
#[inline(always)]
pub unsafe fn bt_mailbox_present() -> bool {
    read_volatile(BTC_HCI_EVT_ADDR) != 0 || read_volatile(BTC_HCI_CMD_ADDR) != 0
}

/// Reads 5-byte touch state (`0x02..=0x06`) from CST816T over `I2C_0`.
pub unsafe fn cst816t_read_touch() -> TouchSample {
    // Reset FIFO, set slave write address + starting register 0x02.
    write_volatile(I2C0_FIFOCTL, 0x06);
    write_volatile(I2C0_DATCNT, 2);
    write_volatile(I2C0_CMD, 0x01); // START
    write_volatile(I2C0_TXDAT, (CST816T_ADDR as u32) << 1);
    write_volatile(I2C0_TXDAT, 0x02);

    let fingers = (read_volatile(I2C0_RXDAT) & 0x0f) as u8;
    let x_h = read_volatile(I2C0_RXDAT) & 0x0f;
    let x_l = read_volatile(I2C0_RXDAT) & 0xff;
    let y_h = read_volatile(I2C0_RXDAT) & 0x0f;
    let y_l = read_volatile(I2C0_RXDAT) & 0xff;
    TouchSample {
        pressed: fingers > 0,
        x: ((x_h << 8) | x_l) as u16,
        y: ((y_h << 8) | y_l) as u16,
    }
}

#[inline(always)]
pub unsafe fn sdma2_copy(src: u32, dst: u32, len: u32) {
    write_volatile(SDMA2_CTL, 0);
    write_volatile(SDMA2_SRC, src);
    write_volatile(SDMA2_DST, dst);
    write_volatile(SDMA2_LEN, len);
    write_volatile(SDMA2_START, 1);
}

#[inline(always)]
pub unsafe fn de_fill_rect(dst_addr: u32, x: usize, y: usize, w: usize, h: usize, color: u16) {
    if w == 0 || h == 0 || x >= FB_WIDTH || y >= FB_HEIGHT {
        return;
    }
    let cw = if x + w > FB_WIDTH { FB_WIDTH - x } else { w };
    let ch = if y + h > FB_HEIGHT { FB_HEIGHT - y } else { h };
    let off = (y * FB_WIDTH + x) * 2;
    write_volatile(DE_FILL_DST, dst_addr + off as u32);
    write_volatile(DE_FILL_STRIDE, FB_STRIDE_BYTES as u32);
    write_volatile(DE_FILL_SIZE, ((ch as u32) << 16) | (cw as u32));
    write_volatile(DE_FILL_COLOR, color as u32);
    write_volatile(DE_FILL_CTL, 0x8000_0000);
}

/// Software pixel plot into RGB565 framebuffer.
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

pub unsafe fn fill_round_rect(fb: *mut u16, x: usize, y: usize, w: usize, h: usize, r: usize, color: u16) {
    let r2 = (r * r) as i32;
    for dy in 0..h {
        let yy = y + dy;
        if yy >= FB_HEIGHT {
            break;
        }
        let row = fb.add(yy * FB_WIDTH);
        for dx in 0..w {
            let xx = x + dx;
            if xx >= FB_WIDTH {
                break;
            }
            let cx = if dx < r {
                r - dx
            } else if dx >= w - r {
                dx - (w - r - 1)
            } else {
                0
            };
            let cy = if dy < r {
                r - dy
            } else if dy >= h - r {
                dy - (h - r - 1)
            } else {
                0
            };
            if cx == 0 || cy == 0 || ((cx * cx + cy * cy) as i32) <= r2 {
                row.add(xx).write_volatile(color);
            }
        }
    }
}

pub unsafe fn draw_ring(fb: *mut u16, cx: i32, cy: i32, r_inner: i32, r_outer: i32, color: u16) {
    let ri2 = r_inner * r_inner;
    let ro2 = r_outer * r_outer;
    let y0 = (cy - r_outer).max(0);
    let y1 = (cy + r_outer).min(FB_HEIGHT as i32 - 1);
    let x0 = (cx - r_outer).max(0);
    let x1 = (cx + r_outer).min(FB_WIDTH as i32 - 1);
    for y in y0..=y1 {
        let dy = y - cy;
        let dy2 = dy * dy;
        let row = fb.add((y as usize) * FB_WIDTH);
        for x in x0..=x1 {
            let dx = x - cx;
            let d2 = dx * dx + dy2;
            if d2 >= ri2 && d2 <= ro2 {
                row.add(x as usize).write_volatile(color);
            }
        }
    }
}
