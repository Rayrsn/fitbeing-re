//! `krono-os` v0.2.0 — Clean-room `#![no_std]` Rust watch OS kernel for ATS3085S / `krono-emu`.
//! Zero assets copied from stock firmware dumps.

#![no_std]
#![no_main]

mod font;
mod hal;

use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use font::{draw_str_centered, fmt_2d, fmt_u32};
use hal::{
    cst816t_read_touch, de_fill_rect, draw_ring, fill_rect, fill_round_rect, gpio_clear_tp_irq,
    gpio_tp_pressed_pin, read_buttons, read_rtc_date, read_rtc_time, rgb565, sdma2_copy,
    set_backlight, set_motor, wdt_kick, FB_HEIGHT, FB_WIDTH, NVIC_ISER0, NVIC_ISER1,
    PSRAM_BACK_ADDR, PSRAM_FB_ADDR,
};

// Palette — Krono Obsidian & Emerald
const COL_BG: u16 = rgb565(0x09, 0x0c, 0x10);
const COL_PANEL: u16 = rgb565(0x16, 0x1c, 0x24);
const COL_RING: u16 = rgb565(0x28, 0x33, 0x42);
const COL_ACCENT: u16 = rgb565(0x14, 0xd8, 0x90);
const COL_ACCENT_DIM: u16 = rgb565(0x0d, 0x52, 0x3a);
const COL_TEXT: u16 = rgb565(0xf2, 0xf5, 0xf8);
const COL_MUTED: u16 = rgb565(0x88, 0x96, 0xa8);
const COL_WARN: u16 = rgb565(0xf0, 0xb0, 0x30);

const SCREEN_WATCH: u32 = 0;
const SCREEN_SETTINGS: u32 = 1;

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
    Noop_Handler, // NMI
    Default_Handler, // HardFault
    Default_Handler, // MemManage
    Default_Handler, // BusFault
    Default_Handler, // UsageFault
    Noop_Handler, Noop_Handler, Noop_Handler, Noop_Handler,
    Noop_Handler, // SVCall
    Noop_Handler, // DebugMon
    Noop_Handler,
    Noop_Handler, // PendSV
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

#[derive(Clone, Copy)]
struct OsState {
    screen: u32,
    brightness: u8,
    motor_on: bool,
    last_sec: u8,
    last_taps: u32,
    last_btns: u32,
    dirty: bool,
}

unsafe fn present_backbuffer() {
    let total_bytes = (FB_WIDTH * FB_HEIGHT * 2) as u32;
    sdma2_copy(PSRAM_BACK_ADDR as u32, PSRAM_FB_ADDR as u32, total_bytes);
}

unsafe fn draw_watchface(fb: *mut u16, state: &OsState) {
    // Clear via hardware DE_FILL path, then draw ring + ticks + crisp text.
    de_fill_rect(PSRAM_BACK_ADDR as u32, 0, 0, FB_WIDTH, FB_HEIGHT, COL_BG);
    draw_ring(fb, 233, 233, 221, 227, COL_RING);
    draw_ring(fb, 233, 233, 214, 216, COL_ACCENT_DIM);

    // 12 clean cardinal/hour markers around the rim.
    let markers: [(usize, usize, bool); 12] = [
        (233, 26, true),
        (336, 54, false),
        (412, 130, false),
        (440, 233, true),
        (412, 336, false),
        (336, 412, false),
        (233, 440, true),
        (130, 412, false),
        (54, 336, false),
        (26, 233, true),
        (54, 130, false),
        (130, 54, false),
    ];
    for &(mx, my, major) in &markers {
        let (w, h, col) = if major { (6, 6, COL_ACCENT) } else { (4, 4, COL_MUTED) };
        fill_rect(fb, mx.saturating_sub(w / 2), my.saturating_sub(h / 2), w, h, col);
    }

    draw_str_centered(fb, 233, 92, b"KRONO OS 0.2.0", 2, COL_ACCENT);

    // Live RTC HH:MM:SS
    let t = read_rtc_time();
    let mut hh = [0u8; 2];
    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(t.hour, &mut hh);
    fmt_2d(t.min, &mut mm);
    fmt_2d(t.sec, &mut ss);
    let time_buf = [hh[0], hh[1], b':', mm[0], mm[1], b':', ss[0], ss[1]];
    draw_str_centered(fb, 233, 168, &time_buf, 6, COL_TEXT);

    // Live RTC YYYY-MM-DD
    let d = read_rtc_date();
    let mut y4 = [0u8; 10];
    let ys = fmt_u32(d.year as u32, &mut y4);
    let mut mo = [0u8; 2];
    let mut dy = [0u8; 2];
    fmt_2d(d.month, &mut mo);
    fmt_2d(d.day, &mut dy);
    let mut date_buf = [b'-'; 10];
    if ys.len() == 4 {
        date_buf[0..4].copy_from_slice(ys);
    }
    date_buf[5..7].copy_from_slice(&mo);
    date_buf[8..10].copy_from_slice(&dy);
    draw_str_centered(fb, 233, 234, &date_buf, 3, COL_MUTED);

    // Live telemetry pill: TAPS / BTNS
    fill_round_rect(fb, 108, 286, 250, 40, 14, COL_PANEL);
    let mut nb = [0u8; 10];
    let mut bb = [0u8; 10];
    let ts = fmt_u32(state.last_taps, &mut nb);
    let bs = fmt_u32(state.last_btns, &mut bb);
    let mut line = [b' '; 20];
    let mut pos = 0;
    for &c in b"T:" { line[pos] = c; pos += 1; }
    for &c in ts { if pos < 20 { line[pos] = c; pos += 1; } }
    if pos + 4 < 20 {
        for &c in b"  B:" { line[pos] = c; pos += 1; }
        for &c in bs { if pos < 20 { line[pos] = c; pos += 1; } }
    }
    draw_str_centered(fb, 233, 299, &line[..pos], 2, COL_TEXT);

    // Interactive SETTINGS pill button
    fill_round_rect(fb, 133, 352, 200, 48, 20, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 369, b"SETTINGS", 2, COL_ACCENT);
}

unsafe fn draw_settings(fb: *mut u16, state: &OsState) {
    de_fill_rect(PSRAM_BACK_ADDR as u32, 0, 0, FB_WIDTH, FB_HEIGHT, COL_BG);
    draw_ring(fb, 233, 233, 221, 227, COL_RING);
    draw_str_centered(fb, 233, 66, b"SETTINGS", 3, COL_TEXT);

    // Brightness label + bar
    let mut pct_buf = [0u8; 10];
    let ps = fmt_u32(state.brightness as u32, &mut pct_buf);
    let mut bl_lbl = [b' '; 16];
    let mut pos = 0;
    for &c in b"BRIGHT " { bl_lbl[pos] = c; pos += 1; }
    for &c in ps { bl_lbl[pos] = c; pos += 1; }
    bl_lbl[pos] = b'%';
    pos += 1;
    draw_str_centered(fb, 233, 128, &bl_lbl[..pos], 2, COL_MUTED);

    fill_round_rect(fb, 93, 160, 280, 32, 12, COL_PANEL);
    let fill_w = ((state.brightness as usize) * 272) / 100;
    if fill_w > 0 {
        fill_round_rect(fb, 97, 164, fill_w.max(12), 24, 10, COL_ACCENT);
    }

    // - / + buttons
    fill_round_rect(fb, 93, 206, 120, 42, 14, COL_PANEL);
    draw_str_centered(fb, 153, 220, b"-20%", 2, COL_TEXT);
    fill_round_rect(fb, 253, 206, 120, 42, 14, COL_PANEL);
    draw_str_centered(fb, 313, 220, b"+20%", 2, COL_TEXT);

    // Vibrate toggle pill
    let mot_col = if state.motor_on { COL_WARN } else { COL_PANEL };
    let mot_txt = if state.motor_on { b"VIBRATE ON" as &[u8] } else { b"VIBRATE OFF" };
    fill_round_rect(fb, 113, 272, 240, 48, 18, mot_col);
    draw_str_centered(fb, 233, 289, mot_txt, 2, if state.motor_on { COL_BG } else { COL_TEXT });

    // Back button
    fill_round_rect(fb, 133, 352, 200, 48, 20, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 369, b"BACK", 2, COL_ACCENT);
}

unsafe fn handle_tap(state: &mut OsState, x: u16, y: u16) {
    let taps = TAP_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    state.last_taps = taps;
    state.dirty = true;
    match state.screen {
        SCREEN_WATCH => {
            if (120..=346).contains(&x) && (340..=420).contains(&y) {
                state.screen = SCREEN_SETTINGS;
            }
        }
        SCREEN_SETTINGS => {
            if (90..=215).contains(&x) && (200..=255).contains(&y) {
                state.brightness = state.brightness.saturating_sub(20).max(20);
                set_backlight(state.brightness);
            } else if (250..=380).contains(&x) && (200..=255).contains(&y) {
                state.brightness = (state.brightness + 20).min(100);
                set_backlight(state.brightness);
            } else if (110..=356).contains(&x) && (268..=326).contains(&y) {
                state.motor_on = !state.motor_on;
                set_motor(state.motor_on);
            } else if (120..=346).contains(&x) && (340..=420).contains(&y) {
                state.screen = SCREEN_WATCH;
            }
        }
        _ => state.screen = SCREEN_WATCH,
    }
}

#[no_mangle]
pub unsafe extern "C" fn Reset_Handler() {
    // Enable TIMER0 (IRQ 2), button (IRQ 36), and touch (IRQ 37) IRQs in NVIC.
    NVIC_ISER0.write_volatile(1 << 2);
    NVIC_ISER1.write_volatile((1 << (36 - 32)) | (1 << (37 - 32)));
    set_backlight(80);
    set_motor(false);
    wdt_kick();

    let fb = PSRAM_BACK_ADDR as *mut u16;
    let init_t = read_rtc_time();
    let mut state = OsState {
        screen: SCREEN_WATCH,
        brightness: 80,
        motor_on: false,
        last_sec: init_t.sec,
        last_taps: 0,
        last_btns: 0,
        dirty: true,
    };

    let mut prev_pressed = false;
    let mut prev_btn = false;

    loop {
        wdt_kick();

        // Poll / handle touch press edge
        if IRQ_TOUCH.swap(false, Ordering::AcqRel) || gpio_tp_pressed_pin() {
            let s = cst816t_read_touch();
            gpio_clear_tp_irq();
            if s.pressed && !prev_pressed {
                handle_tap(&mut state, s.x, s.y);
            }
            prev_pressed = s.pressed;
        } else {
            prev_pressed = false;
        }

        // Poll / handle crown or side button edge
        let (crown, side) = read_buttons();
        let any_btn = crown || side || IRQ_BTN.swap(false, Ordering::AcqRel);
        if any_btn && !prev_btn {
            let btns = BTN_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            state.last_btns = btns;
            state.screen = if state.screen == SCREEN_WATCH {
                SCREEN_SETTINGS
            } else {
                SCREEN_WATCH
            };
            state.dirty = true;
        }
        prev_btn = crown || side;

        // Refresh clock once per second (do not force redraw on every SysTick wake).
        let _ = IRQ_TICK.swap(false, Ordering::AcqRel);
        let now = read_rtc_time();
        if now.sec != state.last_sec {
            state.last_sec = now.sec;
            if state.screen == SCREEN_WATCH {
                state.dirty = true;
            }
        }

        if state.dirty {
            match state.screen {
                SCREEN_WATCH => draw_watchface(fb, &state),
                _ => draw_settings(fb, &state),
            }
            present_backbuffer();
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
