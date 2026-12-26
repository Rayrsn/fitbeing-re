//! `krono-os` v0.4.0 — Clean-room `#![no_std]` Rust watch OS kernel.
//! Anti-aliased SDF graphics, live drag-following transitions, DAC audio clicks,
//! and full touch/crown/button IRQ support. Zero assets from stock firmware dumps.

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
    bt_mailbox_present, cst816t_read_touch, dac_play_beep, gpio_clear_tp_irq,
    hx3918_read_hr_spo2, read_battery_pct, read_rtc_time, sdma2_copy, set_backlight, set_motor,
    uart1_read_byte, wdt_kick, FB_HEIGHT, FB_WIDTH, GPIOA_IRQ_PD, GPIOB_IRQ_PD, NVIC_ISER0,
    NVIC_ISER1, PSRAM_BACK_ADDR, PSRAM_FB_ADDR,
};
use ui::{
    render_screen, render_screen_id, OsState, SCREEN_COUNT, SCREEN_HEALTH, SCREEN_SETTINGS,
    SCREEN_STOPWATCH, SCREEN_WATCH,
};

const PSRAM_PREV_ADDR: usize = 0x3810_0000;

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
    table[37] = Gpio_Handler;   // IRQ 37: unified GPIOA/GPIOB IRQ in ATS3085S/krono-emu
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

unsafe fn click_sound(state: &OsState, high: bool) {
    if state.sound_on {
        if high {
            dac_play_beep(8, 12, 9000);
        } else {
            dac_play_beep(12, 10, 7000);
        }
    }
}

unsafe fn switch_screen(state: &mut OsState, target: u8, from_right: bool) {
    if target == state.screen {
        return;
    }
    snapshot_prev_frame();
    state.screen = target;
    state.dragging = false;
    state.drag_offset_x = 0;
    let start_x = if from_right { FB_WIDTH as i32 } else { -(FB_WIDTH as i32) };
    state.slide_tween.snap(start_x);
    state.slide_tween.start_to(0, 220);
    state.slide_tween.tick(16);
    state.dirty = true;
}

unsafe fn handle_tap(state: &mut OsState, x: u16, y: u16) {
    let taps = TAP_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    state.last_taps = taps;
    state.dirty = true;
    match state.screen {
        SCREEN_WATCH => {
            if (120..=346).contains(&x) && (328..=400).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_SETTINGS, true);
            }
        }
        SCREEN_HEALTH => {
            if (130..=336).contains(&x) && (344..=410).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_STOPWATCH, true);
            }
        }
        SCREEN_STOPWATCH => {
            if (85..=230).contains(&x) && (274..=340).contains(&y) {
                state.sw_running = !state.sw_running;
                click_sound(state, state.sw_running);
            } else if (238..=382).contains(&x) && (274..=340).contains(&y) {
                state.sw_running = false;
                state.sw_elapsed_ds = 0;
                click_sound(state, false);
            } else if (130..=336).contains(&x) && (344..=410).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_SETTINGS, true);
            }
        }
        SCREEN_SETTINGS => {
            if (85..=220).contains(&x) && (180..=238).contains(&y) {
                state.brightness = state.brightness.saturating_sub(20).max(20);
                state.brightness_tween.start_to(state.brightness as i32, 180);
                set_backlight(state.brightness);
                click_sound(state, false);
            } else if (246..=382).contains(&x) && (180..=238).contains(&y) {
                state.brightness = (state.brightness + 20).min(100);
                state.brightness_tween.start_to(state.brightness as i32, 180);
                set_backlight(state.brightness);
                click_sound(state, true);
            } else if (80..=228).contains(&x) && (244..=306).contains(&y) {
                state.motor_on = !state.motor_on;
                set_motor(state.motor_on);
                click_sound(state, state.motor_on);
            } else if (238..=386).contains(&x) && (244..=306).contains(&y) {
                state.sound_on = !state.sound_on;
                click_sound(state, state.sound_on);
            } else if (120..=346).contains(&x) && (326..=400).contains(&y) {
                click_sound(state, false);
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
        dirty: true,
    };

    let mut prev_pressed = false;
    let mut touch_down_x = 0u16;
    let mut touch_down_y = 0u16;
    let mut touch_cur_x = 0u16;
    let mut touch_moved = false;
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

        // Touch press / live drag / tap-on-release handling
        if IRQ_TOUCH.swap(false, Ordering::AcqRel) {
            let s = cst816t_read_touch();
            gpio_clear_tp_irq();
            if s.pressed {
                if !prev_pressed {
                    touch_down_x = s.x;
                    touch_down_y = s.y;
                    touch_cur_x = s.x;
                    touch_moved = false;
                } else {
                    touch_cur_x = s.x;
                    let dx = (s.x as i32) - (touch_down_x as i32);
                    if dx.abs() >= 18 {
                        if !state.dragging {
                            snapshot_prev_frame();
                            state.dragging = true;
                            touch_moved = true;
                        }
                        state.drag_offset_x = dx.clamp(-(FB_WIDTH as i32) + 4, (FB_WIDTH as i32) - 4);
                        state.dirty = true;
                    }
                }
                prev_pressed = true;
            } else if prev_pressed {
                if touch_moved {
                    let dx = (touch_cur_x as i32) - (touch_down_x as i32);
                    state.dragging = false;
                    state.drag_offset_x = 0;
                    if dx <= -55 {
                        let next_s = (state.screen + 1) % SCREEN_COUNT;
                        state.screen = next_s;
                        state.slide_tween.snap(FB_WIDTH as i32 + dx);
                        state.slide_tween.start_to(0, 200);
                        click_sound(&state, true);
                    } else if dx >= 55 {
                        let prev_s = if state.screen == 0 {
                            SCREEN_COUNT - 1
                        } else {
                            state.screen - 1
                        };
                        state.screen = prev_s;
                        state.slide_tween.snap(-(FB_WIDTH as i32) + dx);
                        state.slide_tween.start_to(0, 200);
                        click_sound(&state, false);
                    } else {
                        // Cancel swipe: snap cleanly back
                        state.slide_tween.snap(0);
                    }
                    state.dirty = true;
                } else {
                    handle_tap(&mut state, touch_down_x, touch_down_y);
                }
                prev_pressed = false;
                touch_moved = false;
            }
        }

        // Crown button (GPIOA pin 10): Watchface -> Sensors; any other screen -> Home!
        if IRQ_BTN_CROWN.swap(false, Ordering::AcqRel) {
            state.last_btns = BTN_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            click_sound(&state, true);
            if state.screen == SCREEN_WATCH {
                switch_screen(&mut state, SCREEN_HEALTH, true);
            } else {
                switch_screen(&mut state, SCREEN_WATCH, false);
            }
        }

        // Side button (GPIOA pin 11): jump to Stopwatch, or toggle START/PAUSE if already there!
        if IRQ_BTN_SIDE.swap(false, Ordering::AcqRel) {
            state.last_btns = BTN_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            if state.screen == SCREEN_STOPWATCH {
                state.sw_running = !state.sw_running;
                click_sound(&state, state.sw_running);
                state.dirty = true;
            } else {
                click_sound(&state, true);
                switch_screen(&mut state, SCREEN_STOPWATCH, true);
            }
        }

        // Crown scroll wheel (GPIOB pin 29): cycle screens (or bump brightness in Settings)
        if IRQ_CROWN_ROT.swap(false, Ordering::AcqRel) {
            if state.screen == SCREEN_SETTINGS {
                let next_bl = if state.brightness >= 100 { 20 } else { state.brightness + 20 };
                state.brightness = next_bl;
                state.brightness_tween.start_to(next_bl as i32, 160);
                set_backlight(next_bl);
                state.dirty = true;
            } else {
                let next_s = (state.screen + 1) % SCREEN_COUNT;
                switch_screen(&mut state, next_s, true);
            }
            click_sound(&state, true);
        }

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
                render_screen_id(PSRAM_BACK_ADDR as u32, target_s, &state);
                let sx = if state.drag_offset_x < 0 {
                    FB_WIDTH as i32 + state.drag_offset_x
                } else {
                    -(FB_WIDTH as i32) + state.drag_offset_x
                };
                blit_slide_horizontal(
                    PSRAM_FB_ADDR as *mut u16,
                    PSRAM_PREV_ADDR as *const u16,
                    PSRAM_BACK_ADDR as *const u16,
                    sx,
                );
            } else if !state.slide_tween.done() {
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
