//! `krono-os` v0.4.0 — Clean-room `#![no_std]` Rust watch OS kernel.
//! Vector table, IRQ dispatch & main event loop. Zero assets from stock firmware dumps.

#![no_std]
#![no_main]

mod gfx;
mod gps;
mod hal;
mod input;
mod state;
mod ui;

use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use gfx::{blit_slide_parallax, Tween};
use gps::feed_gps_byte;
use hal::{
    bt_mailbox_present, cst816t_read_touch, gpio_clear_tp_irq, hx3918_read_hr_spo2,
    read_battery_pct, read_rtc_time, set_backlight, set_motor, uart1_read_byte, wdt_kick,
    FB_WIDTH, GPIOA_IRQ_PD, GPIOB_IRQ_PD, NVIC_ISER0, NVIC_ISER1, PSRAM_BACK_ADDR,
    PSRAM_FB_ADDR, PSRAM_PREV_ADDR,
};
use input::{on_crown_button, on_crown_scroll, on_side_button, TouchTracker};
use state::{
    present_backbuffer, OsState, SCREEN_COUNT, SCREEN_HEALTH, SCREEN_SETTINGS, SCREEN_STOPWATCH,
    SCREEN_WATCH,
};
use ui::{render_screen, render_screen_id};

static IRQ_TOUCH: AtomicBool = AtomicBool::new(false);
static IRQ_BTN_CROWN: AtomicBool = AtomicBool::new(false);
static IRQ_BTN_SIDE: AtomicBool = AtomicBool::new(false);
static IRQ_CROWN_ROT: AtomicBool = AtomicBool::new(false);
static IRQ_TICK: AtomicBool = AtomicBool::new(false);
static TAP_COUNT: AtomicU32 = AtomicU32::new(0);
static BTN_COUNT: AtomicU32 = AtomicU32::new(0);

extern "C" {
    static _stack_top: u8;
}

#[link_section = ".header"]
#[no_mangle]
pub static __HDR_PAD: [u8; 0x200] = [0; 0x200];

#[repr(C)]
pub struct ResetVector {
    pub initial_sp: *const u8,
    pub reset_handler: unsafe extern "C" fn(),
}
unsafe impl Sync for ResetVector {}

#[link_section = ".vector_table.reset_vector"]
#[no_mangle]
pub static __RESET_VECTOR: ResetVector = ResetVector {
    initial_sp: unsafe { &_stack_top },
    reset_handler: Reset_Handler,
};

#[link_section = ".vector_table.exceptions"]
#[no_mangle]
pub static __EXCEPTIONS: [unsafe extern "C" fn(); 14] = [
    Noop_Handler,    // NMI
    Default_Handler, // HardFault
    Default_Handler, // MemManage
    Default_Handler, // BusFault
    Default_Handler, // UsageFault
    Noop_Handler, Noop_Handler, Noop_Handler, Noop_Handler,
    Noop_Handler,    // SVCall
    Noop_Handler,    // DebugMon
    Noop_Handler,
    Noop_Handler,    // PendSV
    SysTick_Handler, // SysTick
];

#[link_section = ".vector_table.irqs"]
#[no_mangle]
pub static __IRQS: [unsafe extern "C" fn(); 64] = {
    let mut table: [unsafe extern "C" fn(); 64] = [Noop_Handler; 64];
    table[2] = SysTick_Handler; // IRQ 2: TIMER0
    table[36] = Gpio_Handler;   // IRQ 36: GPIOA alias
    table[37] = Gpio_Handler;   // IRQ 37: unified GPIOA/GPIOB IRQ
    table
};

#[no_mangle]
pub unsafe extern "C" fn Reset_Handler() {
    NVIC_ISER0.write_volatile(1 << 2);
    NVIC_ISER1.write_volatile((1 << (36 - 32)) | (1 << (37 - 32)));
    set_backlight(80);
    set_motor(false);
    wdt_kick();

    let (init_hr, init_spo2) = hx3918_read_hr_spo2();
    let init_t = read_rtc_time();
    let mut state = OsState {
        screen: SCREEN_WATCH,
        face: 0,
        brightness: 80,
        brightness_tween: Tween::new(80),
        motor_on: false,
        sound_on: true,
        bt_on: bt_mailbox_present(),
        battery_pct: read_battery_pct(),
        hr_bpm: init_hr,
        spo2_pct: init_spo2,
        gps_fix: false,
        gps_sats: 0,
        sw_running: false,
        sw_elapsed_ds: 0,
        last_sec: init_t.sec,
        last_taps: 0,
        last_btns: 0,
        pulse_phase: 0,
        slide_tween: Tween::new(0),
        dragging: false,
        drag_offset_x: 0,
        scrubbing_bl: false,
        pressed_zone: 0,
        bg_baked_mask: 0,
        dirty: true,
    };

    let mut touch = TouchTracker::new();
    let mut nmea_buf = [0u8; 80];
    let mut nmea_pos = 0usize;
    let mut tick_accum_ms = 0u32;

    loop {
        wdt_kick();

        for _ in 0..16 {
            if let Some(b) = uart1_read_byte() {
                feed_gps_byte(b, &mut nmea_pos, &mut nmea_buf, &mut state);
            } else {
                break;
            }
        }

        if IRQ_TOUCH.swap(false, Ordering::AcqRel) {
            let s = cst816t_read_touch();
            gpio_clear_tp_irq();
            let taps = if !s.pressed {
                TAP_COUNT.fetch_add(1, Ordering::Relaxed) + 1
            } else {
                state.last_taps
            };
            touch.process(s, &mut state, taps);
        }

        if IRQ_BTN_CROWN.swap(false, Ordering::AcqRel) {
            let btns = BTN_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            on_crown_button(&mut state, btns);
        }

        if IRQ_BTN_SIDE.swap(false, Ordering::AcqRel) {
            let btns = BTN_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            on_side_button(&mut state, btns);
        }

        if IRQ_CROWN_ROT.swap(false, Ordering::AcqRel) {
            on_crown_scroll(&mut state);
        }

        if IRQ_TICK.swap(false, Ordering::AcqRel) {
            tick_accum_ms = tick_accum_ms.saturating_add(16);
            if !state.slide_tween.done() {
                state.slide_tween.tick(16);
                state.dirty = true;
            }
            if !state.brightness_tween.done() {
                state.brightness_tween.tick(16);
                if state.screen == SCREEN_SETTINGS {
                    state.dirty = true;
                }
            }
            if state.sw_running && tick_accum_ms >= 100 {
                state.sw_elapsed_ds = state.sw_elapsed_ds.saturating_add(1);
                if state.screen == SCREEN_STOPWATCH {
                    state.dirty = true;
                }
            }
            if state.screen == SCREEN_HEALTH && tick_accum_ms >= 80 {
                state.pulse_phase = (state.pulse_phase + 24) % 360;
                state.dirty = true;
            }
            if tick_accum_ms >= 100 {
                tick_accum_ms = 0;
            }
        }

        let now = read_rtc_time();
        if now.sec != state.last_sec {
            state.last_sec = now.sec;
            state.battery_pct = read_battery_pct();
            state.bt_on = bt_mailbox_present();
            let (hr, spo2) = hx3918_read_hr_spo2();
            state.hr_bpm = hr;
            state.spo2_pct = spo2;
            if state.screen == SCREEN_WATCH || state.screen == SCREEN_HEALTH {
                state.dirty = true;
            }
        }

        if state.dirty {
            if state.dragging {
                let target_s = if state.drag_offset_x < 0 {
                    (state.screen + 1) % SCREEN_COUNT
                } else if state.screen == 0 {
                    SCREEN_COUNT - 1
                } else {
                    state.screen - 1
                };
                render_screen_id(PSRAM_BACK_ADDR as u32, target_s, &mut state);
                let sx = if state.drag_offset_x < 0 {
                    FB_WIDTH as i32 + state.drag_offset_x
                } else {
                    -(FB_WIDTH as i32) + state.drag_offset_x
                };
                blit_slide_parallax(
                    PSRAM_FB_ADDR as *mut u16,
                    PSRAM_PREV_ADDR as *const u16,
                    PSRAM_BACK_ADDR as *const u16,
                    sx,
                );
            } else if !state.slide_tween.done() {
                render_screen(PSRAM_BACK_ADDR as u32, &mut state);
                blit_slide_parallax(
                    PSRAM_FB_ADDR as *mut u16,
                    PSRAM_PREV_ADDR as *const u16,
                    PSRAM_BACK_ADDR as *const u16,
                    state.slide_tween.value(),
                );
            } else {
                render_screen(PSRAM_BACK_ADDR as u32, &mut state);
                present_backbuffer();
            }
            state.dirty = false;
        }

        core::arch::asm!("wfi");
    }
}

#[no_mangle]
pub unsafe extern "C" fn SysTick_Handler() {
    IRQ_TICK.store(true, Ordering::Release);
}

/// Unified GPIO ISR handling all ATS3085S / `krono-emu` pin interrupts (`IRQ 36` & `IRQ 37`).
#[no_mangle]
pub unsafe extern "C" fn Gpio_Handler() {
    let pa = GPIOA_IRQ_PD.read_volatile();
    if pa != 0 {
        GPIOA_IRQ_PD.write_volatile(pa);
        if (pa & (1 << 10)) != 0 {
            IRQ_BTN_CROWN.store(true, Ordering::Release);
        }
        if (pa & (1 << 11)) != 0 {
            IRQ_BTN_SIDE.store(true, Ordering::Release);
        }
    }
    let pb = GPIOB_IRQ_PD.read_volatile();
    if pb != 0 {
        GPIOB_IRQ_PD.write_volatile(pb);
        if (pb & (1 << 31)) != 0 {
            IRQ_TOUCH.store(true, Ordering::Release);
        }
        if (pb & (1 << 29)) != 0 {
            IRQ_CROWN_ROT.store(true, Ordering::Release);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn Noop_Handler() {}

#[no_mangle]
pub unsafe extern "C" fn Default_Handler() {
    loop {
        core::arch::asm!("wfi");
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {
        unsafe { core::arch::asm!("wfi") };
    }
}
