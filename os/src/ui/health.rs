use super::{COL_ACCENT, COL_ACCENT_DIM, COL_CORAL, COL_CYAN, COL_MUTED, COL_PANEL, COL_TEXT};
use crate::font::{draw_str_centered, fmt_u32};
use crate::gfx::{draw_arc_deg_aa, draw_ring_aa, fill_circle_aa, fill_round_rect_aa, rgb565, sin_deg_q12};
use crate::state::OsState;

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
    draw_ring_aa(fb, 233, 233, 211, 216, COL_PANEL);
    let spo2_sweep = ((state.spo2_pct.min(100) as i32) * 360) / 100;
    draw_arc_deg_aa(fb, 233, 233, 214, 6, 0, spo2_sweep, COL_CYAN);
    draw_str_centered(fb, 233, 72, b"SENSORS", 3, COL_TEXT);

    let pulse_r = 12 + ((sin_deg_q12(state.pulse_phase) * 4) >> 12);
    fill_circle_aa(fb, 233, 134, pulse_r.max(8) + 4, rgb565(0x46, 0x1a, 0x22));
    fill_circle_aa(fb, 233, 134, pulse_r.max(8), COL_CORAL);

    let mut hb = [0u8; 10];
    let hs = fmt_u32(state.hr_bpm as u32, &mut hb);
    let mut hline = [b' '; 10];
    let mut p = 0;
    for &c in hs { hline[p] = c; p += 1; }
    for &c in b" BPM" { if p < 10 { hline[p] = c; p += 1; } }
    draw_str_centered(fb, 233, 174, &hline[..p], 5, COL_TEXT);

    fill_round_rect_aa(fb, 108, 238, 250, 48, 20, COL_PANEL);
    let mut sb = [0u8; 10];
    let ss = fmt_u32(state.spo2_pct as u32, &mut sb);
    let mut sline = [b' '; 14];
    let mut sp = 0;
    for &c in b"SPO2 " { sline[sp] = c; sp += 1; }
    for &c in ss { if sp < 14 { sline[sp] = c; sp += 1; } }
    if sp < 14 { sline[sp] = b'%'; sp += 1; }
    draw_str_centered(fb, 233, 255, &sline[..sp], 2, COL_CYAN);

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
