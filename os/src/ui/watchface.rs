use super::{
    COL_AMBER, COL_CORAL, COL_CYAN, COL_EMERALD, COL_GLASS_BOT, COL_GLASS_TOP, COL_GOLD,
    COL_MINT, COL_MUTED, COL_RING_TRACK, COL_ROSE, COL_SKY, COL_TEXT,
};
use crate::gfx::{
    cos_deg_q12, draw_gradient_arc_aa, draw_icon_centered, draw_line_aa, draw_ring_aa,
    draw_str_aa_centered, fill_circle_aa, fill_glass_card, fill_glass_circle, fmt_2d, fmt_u32,
    rgb565, sin_deg_q12, FONT_BODY_19, FONT_CAPTION_14, FONT_CLOCK_SM_40, FONT_DISPLAY_84,
    ICON_BOLT_16, ICON_BT_16, ICON_GEAR_22, ICON_HEART_18,
};
use crate::hal::{read_rtc_date, read_rtc_time};
use crate::input::{ZONE_PRIMARY, ZONE_SECONDARY};
use crate::state::{OsState, FACE_CHRONO, FACE_RINGS};

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
    match state.face {
        FACE_CHRONO => draw_chrono(fb, state),
        FACE_RINGS => draw_rings(fb, state),
        _ => draw_solar(fb, state),
    }
}

/// Face 0 — Solar Minimal: huge Inter Light 84 px tabular clock + 3 glass complications.
unsafe fn draw_solar(fb: *mut u16, state: &OsState) {
    let t = read_rtc_time();
    let d = read_rtc_date();

    // Outer sweeping gradient seconds ring
    draw_ring_aa(fb, 233, 233, 214, 218, COL_RING_TRACK);
    let sec_sweep = ((t.sec as i32) * 360) / 60;
    if sec_sweep > 0 {
        draw_gradient_arc_aa(fb, 233, 233, 216, 5, 0, sec_sweep, COL_EMERALD, COL_MINT);
    }

    // Subtle top status pill: BT indicator + face dot
    if state.bt_on {
        draw_icon_centered(fb, &ICON_BT_16, 233, 88, COL_CYAN);
    } else {
        fill_circle_aa(fb, 233, 88, 3, COL_MUTED);
    }

    // Hero Inter Light 84 px tabular clock
    let mut hh = [0u8; 2];
    let mut mm = [0u8; 2];
    fmt_2d(t.hour, &mut hh);
    fmt_2d(t.min, &mut mm);
    let time_buf = [hh[0], hh[1], b':', mm[0], mm[1]];
    draw_str_aa_centered(fb, &FONT_DISPLAY_84, 233, 180, &time_buf, COL_TEXT, -1);

    // Subtle clean date below clock
    let mut dy = [0u8; 2];
    let mut mo = [0u8; 2];
    fmt_2d(d.month, &mut mo);
    fmt_2d(d.day, &mut dy);
    let date_buf = [mo[0], mo[1], b'/', dy[0], dy[1]];
    draw_str_aa_centered(fb, &FONT_BODY_19, 233, 250, &date_buf, COL_MUTED, 1);

    // 3 circular watchOS-style glass complications (Battery | Heart Rate | Settings)
    let cy = 342;
    let r = 34;

    // Left: Battery arc + lightning bolt
    let lx = 148;
    fill_glass_circle(fb, lx, cy, r, COL_GLASS_TOP, COL_GLASS_BOT, 38);
    draw_ring_aa(fb, lx, cy, r - 4, r - 1, COL_RING_TRACK);
    let b_sweep = ((state.battery_pct.min(100) as i32) * 360) / 100;
    draw_gradient_arc_aa(fb, lx, cy, r - 2, 4, 0, b_sweep.max(12), COL_EMERALD, COL_CYAN);
    draw_icon_centered(fb, &ICON_BOLT_16, lx, cy - 8, COL_EMERALD);
    let mut bp = [0u8; 10];
    let bs = fmt_u32(state.battery_pct as u32, &mut bp);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, lx, cy + 12, bs, COL_TEXT, 0);

    // Center: Heart rate complication -> opens Sensors
    let mx = 233;
    let m_top = if state.pressed_zone == ZONE_SECONDARY { rgb565(0x3c, 0x20, 0x28) } else { COL_GLASS_TOP };
    fill_glass_circle(fb, mx, cy, r, m_top, COL_GLASS_BOT, 44);
    draw_icon_centered(fb, &ICON_HEART_18, mx, cy - 10, COL_CORAL);
    let mut hb = [0u8; 10];
    let hs = fmt_u32(state.hr_bpm as u32, &mut hb);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, mx, cy + 12, hs, COL_TEXT, 0);

    // Right: Settings glossy gear button
    let rx = 318;
    let r_top = if state.pressed_zone == ZONE_PRIMARY { rgb565(0x1e, 0x48, 0x3e) } else { COL_GLASS_TOP };
    let r_bot = if state.pressed_zone == ZONE_PRIMARY { rgb565(0x12, 0x2c, 0x28) } else { COL_GLASS_BOT };
    fill_glass_circle(fb, rx, cy, r, r_top, r_bot, 48);
    draw_icon_centered(fb, &ICON_GEAR_22, rx, cy, COL_TEXT);
}

/// Face 1 — Chronograph: precision 60-tick dial + sleek AA hands + date window.
unsafe fn draw_chrono(fb: *mut u16, state: &OsState) {
    let t = read_rtc_time();
    let d = read_rtc_date();

    // Subtle frosted date window at 3 o'clock
    fill_glass_card(fb, 326, 214, 48, 38, 10, COL_GLASS_TOP, COL_GLASS_BOT, 40);
    let mut dy = [0u8; 2];
    fmt_2d(d.day, &mut dy);
    draw_str_aa_centered(fb, &FONT_BODY_19, 350, 233, &dy, COL_TEXT, 0);

    // Subtle brand mark at 12 o'clock
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 233, 128, b"KRONO", COL_MUTED, 3);

    // Battery mini-arc at 6 o'clock
    draw_ring_aa(fb, 233, 336, 20, 24, COL_RING_TRACK);
    let bs = ((state.battery_pct.min(100) as i32) * 360) / 100;
    draw_gradient_arc_aa(fb, 233, 336, 22, 4, 0, bs.max(12), COL_EMERALD, COL_CYAN);
    draw_icon_centered(fb, &ICON_BOLT_16, 233, 336, COL_EMERALD);

    // Hands: hour, minute, sweeping second with counterweight
    let hour_deg = ((t.hour % 12) as i32) * 30 + (t.min as i32) / 2;
    let min_deg = (t.min as i32) * 6;
    let sec_deg = (t.sec as i32) * 6;

    let hx = 233 + ((108 * sin_deg_q12(hour_deg)) >> 12);
    let hy = 233 - ((108 * cos_deg_q12(hour_deg)) >> 12);
    let mx = 233 + ((162 * sin_deg_q12(min_deg)) >> 12);
    let my = 233 - ((162 * cos_deg_q12(min_deg)) >> 12);
    let sx = 233 + ((188 * sin_deg_q12(sec_deg)) >> 12);
    let sy = 233 - ((188 * cos_deg_q12(sec_deg)) >> 12);
    let bx = 233 - ((36 * sin_deg_q12(sec_deg)) >> 12);
    let by = 233 + ((36 * cos_deg_q12(sec_deg)) >> 12);

    // Subtle soft shadow offset beneath hands
    draw_line_aa(fb, 235, 236, hx + 2, hy + 3, 10, rgb565(0x06, 0x08, 0x0c));
    draw_line_aa(fb, 235, 236, mx + 2, my + 3, 7, rgb565(0x06, 0x08, 0x0c));

    draw_line_aa(fb, 233, 233, hx, hy, 9, COL_TEXT);
    draw_line_aa(fb, 233, 233, mx, my, 6, COL_TEXT);
    draw_line_aa(fb, bx, by, sx, sy, 3, COL_CORAL);

    // Center cap
    fill_circle_aa(fb, 233, 233, 8, COL_TEXT);
    fill_circle_aa(fb, 233, 233, 4, COL_CORAL);
}

/// Face 2 — Activity Rings: triple nested gradient rings (HR / SpO2 / Battery) + crisp time.
unsafe fn draw_rings(fb: *mut u16, state: &OsState) {
    let t = read_rtc_time();

    // Outer ring: Heart Rate (coral -> rose) — inset cleanly clear of page dots
    draw_ring_aa(fb, 233, 224, 174, 190, rgb565(0x28, 0x10, 0x16));
    let hr_sweep = (((state.hr_bpm as i32).clamp(40, 180) - 40) * 360) / 140;
    draw_gradient_arc_aa(fb, 233, 224, 182, 16, 0, hr_sweep.max(36), COL_CORAL, COL_ROSE);

    // Middle ring: SpO2 (emerald -> mint)
    draw_ring_aa(fb, 233, 224, 152, 168, rgb565(0x0e, 0x26, 0x20));
    let sp_sweep = ((state.spo2_pct.min(100) as i32) * 360) / 100;
    draw_gradient_arc_aa(fb, 233, 224, 160, 16, 0, sp_sweep.max(36), COL_EMERALD, COL_MINT);

    // Inner ring: Battery (cyan -> sky)
    draw_ring_aa(fb, 233, 224, 130, 146, rgb565(0x10, 0x22, 0x30));
    let bt_sweep = ((state.battery_pct.min(100) as i32) * 360) / 100;
    draw_gradient_arc_aa(fb, 233, 224, 138, 16, 0, bt_sweep.max(24), COL_CYAN, COL_SKY);

    // Center digital clock
    let mut hh = [0u8; 2];
    let mut mm = [0u8; 2];
    fmt_2d(t.hour, &mut hh);
    fmt_2d(t.min, &mut mm);
    let time_buf = [hh[0], hh[1], b':', mm[0], mm[1]];
    draw_str_aa_centered(fb, &FONT_CLOCK_SM_40, 233, 210, &time_buf, COL_TEXT, 0);

    // Compact legend row inside ring
    let mut hb = [0u8; 10];
    let hs = fmt_u32(state.hr_bpm as u32, &mut hb);
    draw_icon_centered(fb, &ICON_HEART_18, 198, 262, COL_CORAL);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 224, 262, hs, COL_TEXT, 0);

    let mut bp = [0u8; 10];
    let bs = fmt_u32(state.battery_pct as u32, &mut bp);
    draw_icon_centered(fb, &ICON_BOLT_16, 258, 262, COL_AMBER);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 282, 262, bs, COL_GOLD, 0);
}
