use super::{
    COL_ACCENT, COL_ACCENT_DIM, COL_CYAN, COL_MUTED, COL_PANEL, COL_SLATE, COL_TEXT,
};
use crate::font::{draw_str_centered, fmt_2d, fmt_u32};
use crate::gfx::{draw_arc_deg_aa, draw_ring_aa, fill_circle_aa, fill_round_rect_aa};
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

    fill_round_rect_aa(fb, 133, 338, 200, 48, 24, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 355, b"SETTINGS", 2, COL_ACCENT);
}
