//! Clean-room multi-screen watch UI renderer for `krono-os v0.4.0`.
//! Uses single-pass SDF anti-aliased arcs, rings, rounded buttons, smooth tweened sliders,
//! and zero assets from stock firmware dumps.

use crate::anim::{draw_arc_deg_aa, sin_deg_q12, Tween};
use crate::font::{draw_str_centered, fmt_2d, fmt_u32};
use crate::hal::{
    de_fill_rect, draw_ring_aa, fill_circle_aa, fill_round_rect_aa, read_rtc_date, read_rtc_time,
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
pub const COL_SLATE: u16 = rgb565(0x2a, 0x34, 0x42);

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
    pub sound_on: bool,
    pub bt_on: bool,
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
    pub dragging: bool,
    pub drag_offset_x: i32,
    pub dirty: bool,
}

unsafe fn draw_page_dots(fb: *mut u16, active: u8) {
    let spacing = 22usize;
    let total_w = (SCREEN_COUNT as usize - 1) * spacing;
    let start_x = 233 - total_w / 2;
    for i in 0..SCREEN_COUNT {
        let cx = (start_x + i as usize * spacing) as i32;
        if i == active {
            fill_circle_aa(fb, cx, 424, 5, COL_ACCENT);
        } else {
            fill_circle_aa(fb, cx, 424, 3, COL_SLATE);
        }
    }
}

pub unsafe fn render_screen(fb_addr: u32, state: &OsState) {
    render_screen_id(fb_addr, state.screen, state);
}

pub unsafe fn render_screen_id(fb_addr: u32, screen_id: u8, state: &OsState) {
    let fb = fb_addr as *mut u16;
    de_fill_rect(fb_addr, 0, 0, FB_WIDTH, FB_HEIGHT, COL_BG);
    draw_ring_aa(fb, 233, 233, 222, 227, COL_RING);
    match screen_id {
        SCREEN_WATCH => draw_watchface(fb, state),
        SCREEN_HEALTH => draw_health(fb, state),
        SCREEN_STOPWATCH => draw_stopwatch(fb, state),
        _ => draw_settings(fb, state),
    }
    draw_page_dots(fb, screen_id);
}

unsafe fn draw_watchface(fb: *mut u16, state: &OsState) {
    let t = read_rtc_time();
    // Subtle track beneath the outer animated seconds arc
    draw_ring_aa(fb, 233, 233, 211, 216, COL_PANEL);
    let sec_sweep = ((t.sec as i32) * 360) / 60;
    if sec_sweep > 0 {
        draw_arc_deg_aa(fb, 233, 233, 214, 6, 0, sec_sweep, COL_ACCENT);
    }

    // Inner subtle battery arc (top-left segment, cleanly inset inside seconds track)
    draw_arc_deg_aa(fb, 233, 233, 196, 4, 330, 60, COL_PANEL);
    let batt_sweep = ((state.battery_pct.min(100) as i32) * 60) / 100;
    draw_arc_deg_aa(fb, 233, 233, 196, 4, 330, batt_sweep.max(3), COL_CYAN);

    // 12 crisp cardinal dots positioned inside the battery ring (no arc overlap!)
    let markers: [(i32, i32, bool); 12] = [
        (233, 49, true),  (325, 74, false), (392, 141, false),
        (417, 233, true), (392, 325, false), (325, 392, false),
        (233, 417, true), (141, 392, false), (74, 325, false),
        (49, 233, true),  (74, 141, false), (141, 74, false),
    ];
    for &(mx, my, major) in &markers {
        // Skip bottom marker so it doesn't crowd the page dots
        if mx == 233 && my == 417 {
            continue;
        }
        let (r, col) = if major { (4, COL_ACCENT) } else { (2, COL_MUTED) };
        fill_circle_aa(fb, mx, my, r, col);
    }

    draw_str_centered(fb, 233, 92, b"KRONO OS 0.4.0", 2, COL_ACCENT);

    let mut hh = [0u8; 2];
    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(t.hour, &mut hh);
    fmt_2d(t.min, &mut mm);
    fmt_2d(t.sec, &mut ss);
    let time_buf = [hh[0], hh[1], b':', mm[0], mm[1], b':', ss[0], ss[1]];
    draw_str_centered(fb, 233, 160, &time_buf, 6, COL_TEXT);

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
    draw_str_centered(fb, 233, 224, &date_buf, 3, COL_MUTED);

    // Anti-aliased telemetry pill: TAPS / BTNS / BATT% + BT dot
    fill_round_rect_aa(fb, 82, 272, 302, 42, 21, COL_PANEL);
    fill_circle_aa(fb, 102, 293, 4, if state.bt_on { COL_CYAN } else { COL_SLATE });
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
    draw_str_centered(fb, 240, 286, &line[..pos], 2, COL_TEXT);

    // Interactive anti-aliased SETTINGS pill button
    fill_round_rect_aa(fb, 133, 338, 200, 48, 24, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 355, b"SETTINGS", 2, COL_ACCENT);
}

unsafe fn draw_health(fb: *mut u16, state: &OsState) {
    draw_ring_aa(fb, 233, 233, 211, 216, COL_PANEL);
    let spo2_sweep = ((state.spo2_pct.min(100) as i32) * 360) / 100;
    draw_arc_deg_aa(fb, 233, 233, 214, 6, 0, spo2_sweep, COL_CYAN);
    draw_str_centered(fb, 233, 72, b"SENSORS", 3, COL_TEXT);

    // Smooth anti-aliased pulsing heart dot driven by Q12 sine
    let pulse_r = 12 + ((sin_deg_q12(state.pulse_phase) * 4) >> 12);
    fill_circle_aa(fb, 233, 134, pulse_r.max(8) + 4, rgb565(0x46, 0x1a, 0x22));
    fill_circle_aa(fb, 233, 134, pulse_r.max(8), COL_CORAL);

    // HR BPM
    let mut hb = [0u8; 10];
    let hs = fmt_u32(state.hr_bpm as u32, &mut hb);
    let mut hline = [b' '; 10];
    let mut p = 0;
    for &c in hs { hline[p] = c; p += 1; }
    for &c in b" BPM" { if p < 10 { hline[p] = c; p += 1; } }
    draw_str_centered(fb, 233, 174, &hline[..p], 5, COL_TEXT);

    // SpO2 card
    fill_round_rect_aa(fb, 108, 238, 250, 48, 20, COL_PANEL);
    let mut sb = [0u8; 10];
    let ss = fmt_u32(state.spo2_pct as u32, &mut sb);
    let mut sline = [b' '; 14];
    let mut sp = 0;
    for &c in b"SPO2 " { sline[sp] = c; sp += 1; }
    for &c in ss { if sp < 14 { sline[sp] = c; sp += 1; } }
    if sp < 14 { sline[sp] = b'%'; sp += 1; }
    draw_str_centered(fb, 233, 255, &sline[..sp], 2, COL_CYAN);

    // GPS status card
    fill_round_rect_aa(fb, 108, 298, 250, 44, 18, COL_PANEL);
    let mut gb = [0u8; 10];
    if state.gps_fix {
        let gs = fmt_u32(state.gps_sats as u32, &mut gb);
        let mut gline = [b' '; 16];
        let mut gp = 0;
        for &c in b"GPS FIX " { gline[gp] = c; gp += 1; }
        for &c in gs { if gp < 16 { gline[gp] = c; gp += 1; } }
        for &c in b" SAT" { if gp < 16 { gline[gp] = c; gp += 1; } }
        draw_str_centered(fb, 233, 313, &gline[..gp], 2, COL_ACCENT);
    } else {
        draw_str_centered(fb, 233, 313, b"GPS SEARCHING", 2, COL_MUTED);
    }

    fill_round_rect_aa(fb, 143, 354, 180, 44, 22, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 369, b"NEXT", 2, COL_ACCENT);
}

unsafe fn draw_stopwatch(fb: *mut u16, state: &OsState) {
    let total_s = state.sw_elapsed_ds / 10;
    let ds = (state.sw_elapsed_ds % 10) as u8;
    let sec = (total_s % 60) as u8;
    let min = ((total_s / 60) % 100) as u8;

    draw_ring_aa(fb, 233, 233, 211, 216, COL_PANEL);
    let sweep = (((state.sw_elapsed_ds % 600) as i32) * 360) / 600;
    if sweep > 0 {
        let col = if state.sw_running { COL_ACCENT } else { COL_WARN };
        draw_arc_deg_aa(fb, 233, 233, 214, 6, 0, sweep, col);
    }

    draw_str_centered(fb, 233, 92, b"STOPWATCH", 3, COL_TEXT);

    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(min, &mut mm);
    fmt_2d(sec, &mut ss);
    let sw_buf = [mm[0], mm[1], b':', ss[0], ss[1], b'.', b'0' + ds];
    draw_str_centered(fb, 233, 178, &sw_buf, 6, COL_TEXT);

    // START / PAUSE + RESET
    let run_col = if state.sw_running { COL_WARN } else { COL_ACCENT };
    let run_lbl = if state.sw_running { b"PAUSE" as &[u8] } else { b"START" };
    fill_round_rect_aa(fb, 93, 282, 130, 50, 25, run_col);
    draw_str_centered(fb, 158, 300, run_lbl, 2, COL_BG);

    fill_round_rect_aa(fb, 243, 282, 130, 50, 25, COL_PANEL);
    draw_str_centered(fb, 308, 300, b"RESET", 2, COL_TEXT);

    fill_round_rect_aa(fb, 143, 354, 180, 44, 22, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 369, b"NEXT", 2, COL_ACCENT);
}

unsafe fn draw_settings(fb: *mut u16, state: &OsState) {
    draw_str_centered(fb, 233, 62, b"SETTINGS", 3, COL_TEXT);

    let shown_bl = state.brightness_tween.value_spring().clamp(0, 100) as usize;
    let mut pct_buf = [0u8; 10];
    let ps = fmt_u32(state.brightness as u32, &mut pct_buf);
    let mut bl_lbl = [b' '; 16];
    let mut pos = 0;
    for &c in b"BRIGHT " { bl_lbl[pos] = c; pos += 1; }
    for &c in ps { bl_lbl[pos] = c; pos += 1; }
    bl_lbl[pos] = b'%';
    pos += 1;
    draw_str_centered(fb, 233, 114, &bl_lbl[..pos], 2, COL_MUTED);

    // Smooth AA slider track + fill + crisp white thumb
    fill_round_rect_aa(fb, 93, 144, 280, 28, 14, COL_PANEL);
    let fill_w = (shown_bl * 272) / 100;
    if fill_w > 0 {
        fill_round_rect_aa(fb, 97, 148, fill_w.max(20), 20, 10, COL_ACCENT);
    }
    let thumb_x = (97 + fill_w.clamp(12, 260)) as i32;
    fill_circle_aa(fb, thumb_x, 158, 12, COL_TEXT);

    fill_round_rect_aa(fb, 93, 188, 120, 42, 21, COL_PANEL);
    draw_str_centered(fb, 153, 202, b"-20%", 2, COL_TEXT);
    fill_round_rect_aa(fb, 253, 188, 120, 42, 21, COL_PANEL);
    draw_str_centered(fb, 313, 202, b"+20%", 2, COL_TEXT);

    // Two clean side-by-side toggles: VIBRATE & SOUND
    let mot_col = if state.motor_on { COL_WARN } else { COL_PANEL };
    let mot_txt = if state.motor_on { b"VIB ON" as &[u8] } else { b"VIB OFF" };
    fill_round_rect_aa(fb, 88, 250, 136, 48, 24, mot_col);
    draw_str_centered(fb, 156, 267, mot_txt, 2, if state.motor_on { COL_BG } else { COL_TEXT });

    let snd_col = if state.sound_on { COL_CYAN } else { COL_PANEL };
    let snd_txt = if state.sound_on { b"SND ON" as &[u8] } else { b"SND OFF" };
    fill_round_rect_aa(fb, 242, 250, 136, 48, 24, snd_col);
    draw_str_centered(fb, 310, 267, snd_txt, 2, if state.sound_on { COL_BG } else { COL_TEXT });

    // Back pill
    fill_round_rect_aa(fb, 133, 336, 200, 48, 24, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 353, b"BACK", 2, COL_ACCENT);
}
