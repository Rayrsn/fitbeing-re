//! `krono-os` v0.3.0 — Clean-room `#![no_std]` Rust watch OS kernel with fluid animations.
//! Zero assets copied from stock firmware dumps.

#![no_std]
#![no_main]

mod anim;
mod font;
mod hal;
mod ui;

use anim::{blit_slide_horizontal, Tween};
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use hal::{
    cst816t_read_touch, gpio_clear_tp_irq, gpio_tp_pressed_pin, hx3918_read_hr_spo2,
    read_battery_pct, read_buttons, read_rtc_time, sdma2_copy, set_backlight, set_motor,
    uart1_read_byte, wdt_kick, FB_HEIGHT, FB_WIDTH, NVIC_ISER0, NVIC_ISER1, PSRAM_BACK_ADDR,
    PSRAM_FB_ADDR,
};
use ui::{
    render_screen, OsState, SCREEN_COUNT, SCREEN_HEALTH, SCREEN_SETTINGS, SCREEN_STOPWATCH,
    SCREEN_WATCH,
};

const PSRAM_PREV_ADDR: usize = 0x3810_0000;

static IRQ_TOUCH: AtomicBool = AtomicBool::new(false);
static IRQ_BTN: AtomicBool = AtomicBool::new(false);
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
    table[36] = Button_Handler; // IRQ 36: GPIOA (crown/side buttons)
    table[37] = Touch_Handler;  // IRQ 37: GPIOB pin 31 (CST816T touch)
    table
};

unsafe fn snapshot_prev_frame() {
    let src = PSRAM_FB_ADDR as *const u32;
    let dst = PSRAM_PREV_ADDR as *mut u32;
    let words = (FB_WIDTH * FB_HEIGHT) / 2;
    for i in 0..words {
        dst.add(i).write_volatile(src.add(i).read_volatile());
    }
}

unsafe fn present_backbuffer() {
    let total = (FB_WIDTH * FB_HEIGHT * 2) as u32;
    sdma2_copy(PSRAM_BACK_ADDR as u32, PSRAM_FB_ADDR as u32, total);
}

unsafe fn switch_screen(state: &mut OsState, target: u8, from_right: bool) {
    if target == state.screen {
        return;
    }
    snapshot_prev_frame();
    state.screen = target;
    let start_x = if from_right { FB_WIDTH as i32 } else { -(FB_WIDTH as i32) };
    state.slide_tween.snap(start_x);
    state.slide_tween.start_to(0, 240);
    state.slide_tween.tick(16);
    state.dirty = true;
}

unsafe fn handle_tap(state: &mut OsState, x: u16, y: u16) {
    let taps = TAP_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    state.last_taps = taps;
    state.dirty = true;
    match state.screen {
        SCREEN_WATCH => {
            if (120..=346).contains(&x) && (335..=415).contains(&y) {
                switch_screen(state, SCREEN_SETTINGS, true);
            }
        }
        SCREEN_HEALTH => {
            if (130..=336).contains(&x) && (350..=415).contains(&y) {
                switch_screen(state, SCREEN_STOPWATCH, true);
            }
        }
        SCREEN_STOPWATCH => {
            if (85..=225).contains(&x) && (280..=340).contains(&y) {
                state.sw_running = !state.sw_running;
            } else if (238..=380).contains(&x) && (280..=340).contains(&y) {
                state.sw_running = false;
                state.sw_elapsed_ds = 0;
            } else if (130..=336).contains(&x) && (350..=415).contains(&y) {
                switch_screen(state, SCREEN_SETTINGS, true);
            }
        }
        SCREEN_SETTINGS => {
            if (90..=215).contains(&x) && (200..=255).contains(&y) {
                state.brightness = state.brightness.saturating_sub(20).max(20);
                state.brightness_tween.start_to(state.brightness as i32, 180);
                set_backlight(state.brightness);
            } else if (250..=380).contains(&x) && (200..=255).contains(&y) {
                state.brightness = (state.brightness + 20).min(100);
                state.brightness_tween.start_to(state.brightness as i32, 180);
                set_backlight(state.brightness);
            } else if (110..=356).contains(&x) && (268..=326).contains(&y) {
                state.motor_on = !state.motor_on;
                set_motor(state.motor_on);
            } else if (120..=346).contains(&x) && (340..=420).contains(&y) {
                switch_screen(state, SCREEN_WATCH, false);
            }
        }
        _ => switch_screen(state, SCREEN_WATCH, false),
    }
}

/// Minimal zero-alloc `$GPGGA` satellite detector over `UART_1`.
fn feed_gps_byte(b: u8, nmea_pos: &mut usize, nmea_buf: &mut [u8; 80], state: &mut OsState) {
    if b == b'$' {
        *nmea_pos = 0;
    }
    if *nmea_pos < nmea_buf.len() {
        nmea_buf[*nmea_pos] = b;
        *nmea_pos += 1;
    }
    if b == b'\n' && *nmea_pos >= 20 && &nmea_buf[..6] == b"$GPGGA" {
        // Count commas to locate fix quality (field 6) and sats (field 7).
        let mut commas = 0usize;
        let mut sats = 0u8;
        for &c in &nmea_buf[..*nmea_pos] {
            if c == b',' {
                commas += 1;
                continue;
            }
            if commas == 7 && c.is_ascii_digit() {
                sats = sats.saturating_mul(10).saturating_add(c - b'0');
            } else if commas >= 8 {
                break;
            }
        }
        state.gps_fix = sats > 0;
        state.gps_sats = sats;
        if state.screen == SCREEN_HEALTH {
            state.dirty = true;
        }
        *nmea_pos = 0;
    }
}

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
        brightness: 80,
        brightness_tween: Tween::new(80),
        motor_on: false,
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
        dirty: true,
    };

    let mut prev_pressed = false;
    let mut touch_down_x = 0u16;
    let mut touch_cur_x = 0u16;
    let mut touch_cur_y = 0u16;
    let mut prev_btn = false;
    let mut nmea_buf = [0u8; 80];
    let mut nmea_pos = 0usize;
    let mut tick_accum_ms = 0u32;

    loop {
        wdt_kick();

        // Drain any pending GPS bytes from UART_1
        for _ in 0..16 {
            if let Some(b) = uart1_read_byte() {
                feed_gps_byte(b, &mut nmea_pos, &mut nmea_buf, &mut state);
            } else {
                break;
            }
        }

        // Touch press / swipe / release handling
        if IRQ_TOUCH.swap(false, Ordering::AcqRel) || gpio_tp_pressed_pin() {
            let s = cst816t_read_touch();
            gpio_clear_tp_irq();
            if s.pressed {
                if !prev_pressed {
                    touch_down_x = s.x;
                    // Also trigger immediate tap response for single-shot touch tests
                    handle_tap(&mut state, s.x, s.y);
                }
                touch_cur_x = s.x;
                touch_cur_y = s.y;
                prev_pressed = true;
            } else if prev_pressed {
                let dx = (touch_cur_x as i32) - (touch_down_x as i32);
                if dx <= -70 {
                    let next_s = (state.screen + 1) % SCREEN_COUNT;
                    switch_screen(&mut state, next_s, true);
                } else if dx >= 70 {
                    let prev_s = if state.screen == 0 { SCREEN_COUNT - 1 } else { state.screen - 1 };
                    switch_screen(&mut state, prev_s, false);
                }
                let _ = touch_cur_y;
                prev_pressed = false;
            }
        } else {
            prev_pressed = false;
        }

        // Crown / side button cycles screens cleanly
        let (crown, side) = read_buttons();
        let any_btn = crown || side || IRQ_BTN.swap(false, Ordering::AcqRel);
        if any_btn && !prev_btn {
            state.last_btns = BTN_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            let next_s = (state.screen + 1) % SCREEN_COUNT;
            switch_screen(&mut state, next_s, true);
        }
        prev_btn = crown || side;

        // Tick animations & timers on SysTick (~16 ms)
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

        // Refresh RTC clock & sensors once per second
        let now = read_rtc_time();
        if now.sec != state.last_sec {
            state.last_sec = now.sec;
            state.battery_pct = read_battery_pct();
            let (hr, spo2) = hx3918_read_hr_spo2();
            state.hr_bpm = hr;
            state.spo2_pct = spo2;
            if state.screen == SCREEN_WATCH || state.screen == SCREEN_HEALTH {
                state.dirty = true;
            }
        }

        if state.dirty {
            if !state.slide_tween.done() {
                render_screen(PSRAM_BACK_ADDR as u32, &state);
                let slide_x = state.slide_tween.value();
                blit_slide_horizontal(
                    PSRAM_FB_ADDR as *mut u16,
                    PSRAM_PREV_ADDR as *const u16,
                    PSRAM_BACK_ADDR as *const u16,
                    slide_x,
                );
            } else {
                render_screen(PSRAM_BACK_ADDR as u32, &state);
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

#[no_mangle]
pub unsafe extern "C" fn Touch_Handler() {
    gpio_clear_tp_irq();
    IRQ_TOUCH.store(true, Ordering::Release);
}

#[no_mangle]
pub unsafe extern "C" fn Button_Handler() {
    hal::GPIOA_IRQ_PD.write_volatile((1 << 10) | (1 << 11));
    IRQ_BTN.store(true, Ordering::Release);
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
