//! Direct MMIO peripheral drivers for `krono-os` (no heap, `#![no_std]`).

#![allow(dead_code)]

use super::regs::*;
use core::ptr::{read_volatile, write_volatile};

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
    ((a & (1 << 10)) == 0, (a & (1 << 11)) == 0)
}

#[inline(always)]
pub unsafe fn read_timer0() -> u32 {
    read_volatile(TIMER0_CNT)
}

#[inline(always)]
pub unsafe fn read_battery_pct() -> u8 {
    let raw = read_volatile(PMUADC_BATADC) & 0x3fff;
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

/// Reads 5-byte touch state (`0x02..=0x06`) from CST816T over `I2C_0`.
pub unsafe fn cst816t_read_touch() -> TouchSample {
    write_volatile(I2C0_FIFOCTL, 0x06);
    write_volatile(I2C0_DATCNT, 2);
    write_volatile(I2C0_CMD, 0x01);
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

/// Emits a short clean-room UI click/tone burst over `DAC_0` (stereo 16-bit PCM).
pub unsafe fn dac_play_beep(half_period: u16, cycles: u16, amp: i16) {
    write_volatile(DAC0_CTL, 0x0002_0001);
    write_volatile(DAC0_FIFO_CTL, 0x03);
    for c in 0..cycles {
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
