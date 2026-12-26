//! Clean-room multi-screen watch UI renderer for `krono-os v0.3.0`.
//! Features fluid radial progress arcs, animated button/heart pulses, and smooth tweened sliders.

use crate::anim::{draw_arc_deg, sin_deg_q12, Tween};
use crate::font::{draw_str_centered, fmt_2d, fmt_u32};
use crate::hal::{
    de_fill_rect, draw_ring, fill_circle, fill_rect, fill_round_rect, read_rtc_date, read_rtc_time,
    rgb565, FB_HEIGHT, FB_WIDTH,
};

// Palette — Krono Obsidian & Emerald
pub const COL_BG: u16 = rgb565(0x09, 0x0c, 0x10);
pub const COL_PANEL: u16 = rgb565(0x16, 0x1c, 0x24);
pub const COL_RING: u16 = rgb565(0x22, 0x2c, 0x38);
pub const COL_ACCENT: u16 = rgb565(0x14, 0xd8, 0x90);
pub const COL_ACCENT_DIM: u16 = rgb565(0x0d, 0x52, 0x3a);
pub const COL_TEXT: u16 = rgb565(0xf2, 0xf5, 0xf8);
pub const COL_MUTED: u16 = rgb565(0x88, 0x96, 0xa8);
pub const COL_WARN: u16 = rgb565(0xf0, 0xb0, 0x30);
pub const COL_CORAL: u16 = rgb565(0xf2, 0x5c, 0x6e);
pub const COL_CYAN: u16 = rgb565(0x38, 0xc8, 0xf0);

pub const SCREEN_WATCH: u8 = 0;
pub const SCREEN_HEALTH: u8 = 1;
pub const SCREEN_STOPWATCH: u8 = 2;
pub const SCREEN_SETTINGS: u8 = 3;
pub const SCREEN_COUNT: u8 = 4;

#[derive(Clone, Copy)]
pub struct OsState {
    pub screen: u8,
    pub brightness: u8,
    pub brightness_tween: Tween,
    pub motor_on: bool,
    pub battery_pct: u8,
    pub hr_bpm: u8,
    pub spo2_pct: u8,
    pub gps_fix: bool,
    pub gps_sats: u8,
    pub sw_running: bool,
    pub sw_elapsed_ds: u32, // tenths of a second
    pub last_sec: u8,
    pub last_taps: u32,
    pub last_btns: u32,
    pub pulse_phase: i32,
    pub slide_tween: Tween,
    pub dirty: bool,
}

unsafe fn draw_page_dots(fb: *mut u16, active: u8) {
    let spacing = 22usize;
    let total_w = (SCREEN_COUNT as usize - 1) * spacing;
    let start_x = 233 - total_w / 2;
    for i in 0..SCREEN_COUNT {
        let cx = (start_x + i as usize * spacing) as i32;
        if i == active {
            fill_circle(fb, cx, 424, 5, COL_ACCENT);
        } else {
            fill_circle(fb, cx, 424, 3, COL_RING);
        }
    }
}

pub unsafe fn render_screen(fb_addr: u32, state: &OsState) {
    let fb = fb_addr as *mut u16;
    de_fill_rect(fb_addr, 0, 0, FB_WIDTH, FB_HEIGHT, COL_BG);
    draw_ring(fb, 233, 233, 222, 227, COL_RING);
    match state.screen {
        SCREEN_WATCH => draw_watchface(fb, state),
        SCREEN_HEALTH => draw_health(fb, state),
        SCREEN_STOPWATCH => draw_stopwatch(fb, state),
        _ => draw_settings(fb, state),
    }
    draw_page_dots(fb, state.screen);
}

unsafe fn draw_watchface(fb: *mut u16, state: &OsState) {
    let t = read_rtc_time();
    // Outer animated seconds arc (0..=360 deg from 12 o'clock)
    let sec_sweep = ((t.sec as i32) * 360) / 60;
    if sec_sweep > 0 {
        draw_arc_deg(fb, 233, 233, 214, 5, 0, sec_sweep, COL_ACCENT);
    }
    // Inner subtle battery arc (top-left segment)
    let batt_sweep = ((state.battery_pct.min(100) as i32) * 60) / 100;
    draw_arc_deg(fb, 233, 233, 198, 4, 330, batt_sweep.max(2), COL_CYAN);

    // 12 clean cardinal markers
    let markers: [(usize, usize, bool); 12] = [
        (233, 26, true), (336, 54, false), (412, 130, false),
        (440, 233, true), (412, 336, false), (336, 412, false),
        (233, 440, true), (130, 412, false), (54, 336, false),
        (26, 233, true), (54, 130, false), (130, 54, false),
    ];
    for &(mx, my, major) in &markers {
        let (w, h, col) = if major { (6, 6, COL_ACCENT) } else { (4, 4, COL_MUTED) };
        fill_rect(fb, mx.saturating_sub(w / 2), my.saturating_sub(h / 2), w, h, col);
    }

    draw_str_centered(fb, 233, 90, b"KRONO OS 0.3.0", 2, COL_ACCENT);

    let mut hh = [0u8; 2];
    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(t.hour, &mut hh);
    fmt_2d(t.min, &mut mm);
    fmt_2d(t.sec, &mut ss);
    let time_buf = [hh[0], hh[1], b':', mm[0], mm[1], b':', ss[0], ss[1]];
    draw_str_centered(fb, 233, 162, &time_buf, 6, COL_TEXT);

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
    draw_str_centered(fb, 233, 226, &date_buf, 3, COL_MUTED);

    // Compact telemetry pill: TAPS / BTNS / BATT%
    fill_round_rect(fb, 88, 276, 290, 40, 14, COL_PANEL);
    let mut nb = [0u8; 10];
    let mut bb = [0u8; 10];
    let mut bp = [0u8; 10];
    let ts = fmt_u32(state.last_taps, &mut nb);
    let bs = fmt_u32(state.last_btns, &mut bb);
    let ps = fmt_u32(state.battery_pct as u32, &mut bp);
    let mut line = [b' '; 24];
    let mut pos = 0;
    for &c in b"T:" { line[pos] = c; pos += 1; }
    for &c in ts { if pos < 24 { line[pos] = c; pos += 1; } }
    for &c in b" B:" { if pos < 24 { line[pos] = c; pos += 1; } }
    for &c in bs { if pos < 24 { line[pos] = c; pos += 1; } }
    for &c in b" BAT:" { if pos < 24 { line[pos] = c; pos += 1; } }
    for &c in ps { if pos < 24 { line[pos] = c; pos += 1; } }
    if pos < 24 { line[pos] = b'%'; pos += 1; }
    draw_str_centered(fb, 233, 289, &line[..pos], 2, COL_TEXT);

    // Interactive SETTINGS button (also reachable by swipe or side button)
    fill_round_rect(fb, 133, 344, 200, 48, 20, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 361, b"SETTINGS", 2, COL_ACCENT);
}

unsafe fn draw_health(fb: *mut u16, state: &OsState) {
    // SpO2 progress ring around rim
    let spo2_sweep = ((state.spo2_pct.min(100) as i32) * 360) / 100;
    draw_arc_deg(fb, 233, 233, 214, 5, 0, spo2_sweep, COL_CYAN);
    draw_str_centered(fb, 233, 72, b"SENSORS", 3, COL_TEXT);

    // Pulsing heart dot animated via Q12 sine
    let pulse_r = 12 + ((sin_deg_q12(state.pulse_phase) * 4) >> 12);
    fill_circle(fb, 233, 136, pulse_r.max(8), COL_CORAL);

    // HR BPM
    let mut hb = [0u8; 10];
    let hs = fmt_u32(state.hr_bpm as u32, &mut hb);
    let mut hline = [b' '; 10];
    let mut p = 0;
    for &c in hs { hline[p] = c; p += 1; }
    for &c in b" BPM" { if p < 10 { hline[p] = c; p += 1; } }
    draw_str_centered(fb, 233, 174, &hline[..p], 5, COL_TEXT);

    // SpO2 card
    fill_round_rect(fb, 108, 240, 250, 48, 16, COL_PANEL);
    let mut sb = [0u8; 10];
    let ss = fmt_u32(state.spo2_pct as u32, &mut sb);
    let mut sline = [b' '; 14];
    let mut sp = 0;
    for &c in b"SPO2 " { sline[sp] = c; sp += 1; }
    for &c in ss { if sp < 14 { sline[sp] = c; sp += 1; } }
    if sp < 14 { sline[sp] = b'%'; sp += 1; }
    draw_str_centered(fb, 233, 257, &sline[..sp], 2, COL_CYAN);

    // GPS status card
    fill_round_rect(fb, 108, 302, 250, 42, 14, COL_PANEL);
    let mut gb = [0u8; 10];
    if state.gps_fix {
        let gs = fmt_u32(state.gps_sats as u32, &mut gb);
        let mut gline = [b' '; 16];
        let mut gp = 0;
        for &c in b"GPS FIX " { gline[gp] = c; gp += 1; }
        for &c in gs { if gp < 16 { gline[gp] = c; gp += 1; } }
        for &c in b" SAT" { if gp < 16 { gline[gp] = c; gp += 1; } }
        draw_str_centered(fb, 233, 316, &gline[..gp], 2, COL_ACCENT);
    } else {
        draw_str_centered(fb, 233, 316, b"GPS SEARCHING", 2, COL_MUTED);
    }

    fill_round_rect(fb, 143, 358, 180, 42, 16, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 372, b"NEXT", 2, COL_ACCENT);
}

unsafe fn draw_stopwatch(fb: *mut u16, state: &OsState) {
    let total_s = state.sw_elapsed_ds / 10;
    let ds = (state.sw_elapsed_ds % 10) as u8;
    let sec = (total_s % 60) as u8;
    let min = ((total_s / 60) % 100) as u8;

    let sweep = (((state.sw_elapsed_ds % 600) as i32) * 360) / 600;
    if sweep > 0 {
        let col = if state.sw_running { COL_ACCENT } else { COL_WARN };
        draw_arc_deg(fb, 233, 233, 214, 6, 0, sweep, col);
    }

    draw_str_centered(fb, 233, 92, b"STOPWATCH", 3, COL_TEXT);

    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(min, &mut mm);
    fmt_2d(sec, &mut ss);
    let sw_buf = [mm[0], mm[1], b':', ss[0], ss[1], b'.', b'0' + ds];
    draw_str_centered(fb, 233, 180, &sw_buf, 6, COL_TEXT);

    // START / PAUSE + RESET
    let run_col = if state.sw_running { COL_WARN } else { COL_ACCENT };
    let run_lbl = if state.sw_running { b"PAUSE" as &[u8] } else { b"START" };
    fill_round_rect(fb, 93, 286, 130, 50, 18, run_col);
    draw_str_centered(fb, 158, 304, run_lbl, 2, COL_BG);

    fill_round_rect(fb, 243, 286, 130, 50, 18, COL_PANEL);
    draw_str_centered(fb, 308, 304, b"RESET", 2, COL_TEXT);

    fill_round_rect(fb, 143, 358, 180, 42, 16, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 372, b"NEXT", 2, COL_ACCENT);
}

unsafe fn draw_settings(fb: *mut u16, state: &OsState) {
    draw_str_centered(fb, 233, 66, b"SETTINGS", 3, COL_TEXT);

    let shown_bl = state.brightness_tween.value().clamp(0, 100) as usize;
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
    let fill_w = (shown_bl * 272) / 100;
    if fill_w > 0 {
        fill_round_rect(fb, 97, 164, fill_w.max(12), 24, 10, COL_ACCENT);
    }

    fill_round_rect(fb, 93, 206, 120, 42, 14, COL_PANEL);
    draw_str_centered(fb, 153, 220, b"-20%", 2, COL_TEXT);
    fill_round_rect(fb, 253, 206, 120, 42, 14, COL_PANEL);
    draw_str_centered(fb, 313, 220, b"+20%", 2, COL_TEXT);

    let mot_col = if state.motor_on { COL_WARN } else { COL_PANEL };
    let mot_txt = if state.motor_on { b"VIBRATE ON" as &[u8] } else { b"VIBRATE OFF" };
    fill_round_rect(fb, 113, 272, 240, 48, 18, mot_col);
    draw_str_centered(fb, 233, 289, mot_txt, 2, if state.motor_on { COL_BG } else { COL_TEXT });

    fill_round_rect(fb, 133, 352, 200, 48, 20, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 369, b"BACK", 2, COL_ACCENT);
}
