use super::{
    COL_ACCENT, COL_ACCENT_DIM, COL_CYAN, COL_MUTED, COL_PANEL, COL_SLATE, COL_TEXT,
};
use crate::gfx::{
    draw_arc_deg_aa, draw_ring_aa, draw_str_aa_centered, fill_circle_aa, fill_round_rect_aa,
    fmt_2d, fmt_u32, FONT_BODY_19, FONT_CAPTION_14, FONT_DISPLAY_84,
};
use crate::hal::{read_rtc_date, read_rtc_time};
use crate::state::OsState;

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
    let t = read_rtc_time();
    draw_ring_aa(fb, 233, 233, 211, 216, COL_PANEL);
    let sec_sweep = ((t.sec as i32) * 360) / 60;
    if sec_sweep > 0 {
        draw_arc_deg_aa(fb, 233, 233, 214, 6, 0, sec_sweep, COL_ACCENT);
    }

    draw_arc_deg_aa(fb, 233, 233, 196, 4, 330, 60, COL_PANEL);
    let batt_sweep = ((state.battery_pct.min(100) as i32) * 60) / 100;
    draw_arc_deg_aa(fb, 233, 233, 196, 4, 330, batt_sweep.max(3), COL_CYAN);

    let markers: [(i32, i32, bool); 12] = [
        (233, 49, true),  (325, 74, false), (392, 141, false),
        (417, 233, true), (392, 325, false), (325, 392, false),
        (233, 417, true), (141, 392, false), (74, 325, false),
        (49, 233, true),  (74, 141, false), (141, 74, false),
    ];
    for &(mx, my, major) in &markers {
        if mx == 233 && my == 417 {
            continue;
        }
        let (r, col) = if major { (4, COL_ACCENT) } else { (2, COL_MUTED) };
        fill_circle_aa(fb, mx, my, r, col);
    }

    draw_str_aa_centered(fb, &FONT_CAPTION_14, 233, 96, b"KRONO OS 0.5", COL_ACCENT, 2);

    let mut hh = [0u8; 2];
    let mut mm = [0u8; 2];
    fmt_2d(t.hour, &mut hh);
    fmt_2d(t.min, &mut mm);
    let time_buf = [hh[0], hh[1], b':', mm[0], mm[1]];
    draw_str_aa_centered(fb, &FONT_DISPLAY_84, 233, 174, &time_buf, COL_TEXT, -1);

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
    draw_str_aa_centered(fb, &FONT_BODY_19, 233, 238, &date_buf, COL_MUTED, 0);

    fill_round_rect_aa(fb, 92, 274, 282, 42, 21, COL_PANEL);
    fill_circle_aa(fb, 114, 295, 4, if state.bt_on { COL_CYAN } else { COL_SLATE });
    let mut nb = [0u8; 10];
    let mut bb = [0u8; 10];
    let mut bp = [0u8; 10];
    let ts = fmt_u32(state.last_taps, &mut nb);
    let bs = fmt_u32(state.last_btns, &mut bb);
    let ps = fmt_u32(state.battery_pct as u32, &mut bp);
    let mut line = [b' '; 28];
    let mut pos = 0;
    for &c in b"T " { line[pos] = c; pos += 1; }
    for &c in ts { if pos < 28 { line[pos] = c; pos += 1; } }
    for &c in b"   B " { if pos < 28 { line[pos] = c; pos += 1; } }
    for &c in bs { if pos < 28 { line[pos] = c; pos += 1; } }
    for &c in b"   BAT " { if pos < 28 { line[pos] = c; pos += 1; } }
    for &c in ps { if pos < 28 { line[pos] = c; pos += 1; } }
    if pos < 28 { line[pos] = b'%'; pos += 1; }
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 240, 295, &line[..pos], COL_TEXT, 0);

    fill_round_rect_aa(fb, 133, 338, 200, 48, 24, COL_ACCENT_DIM);
    draw_str_aa_centered(fb, &FONT_BODY_19, 233, 362, b"Settings", COL_ACCENT, 0);
}
