use super::{COL_ACCENT, COL_ACCENT_DIM, COL_CORAL, COL_CYAN, COL_MUTED, COL_PANEL, COL_TEXT};
use crate::gfx::{
    draw_arc_deg_aa, draw_ring_aa, draw_str_aa_centered, fill_circle_aa, fill_round_rect_aa,
    fmt_u32, rgb565, sin_deg_q12, FONT_BODY_19, FONT_CAPTION_14, FONT_METRIC_52, FONT_TITLE_26,
};
use crate::state::OsState;

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
    draw_ring_aa(fb, 233, 233, 211, 216, COL_PANEL);
    let spo2_sweep = ((state.spo2_pct.min(100) as i32) * 360) / 100;
    draw_arc_deg_aa(fb, 233, 233, 214, 6, 0, spo2_sweep, COL_CYAN);
    draw_str_aa_centered(fb, &FONT_TITLE_26, 233, 76, b"Sensors", COL_TEXT, 0);

    let pulse_r = 12 + ((sin_deg_q12(state.pulse_phase) * 4) >> 12);
    fill_circle_aa(fb, 233, 128, pulse_r.max(8) + 5, rgb565(0x46, 0x1a, 0x22));
    fill_circle_aa(fb, 233, 128, pulse_r.max(8), COL_CORAL);

    let mut hb = [0u8; 10];
    let hs = fmt_u32(state.hr_bpm as u32, &mut hb);
    draw_str_aa_centered(fb, &FONT_METRIC_52, 233, 184, hs, COL_TEXT, 0);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 233, 222, b"BPM", COL_MUTED, 2);

    fill_round_rect_aa(fb, 108, 246, 250, 44, 20, COL_PANEL);
    let mut sb = [0u8; 10];
    let ss = fmt_u32(state.spo2_pct as u32, &mut sb);
    let mut sline = [b' '; 14];
    let mut sp = 0;
    for &c in b"SpO2  " { sline[sp] = c; sp += 1; }
    for &c in ss { if sp < 14 { sline[sp] = c; sp += 1; } }
    if sp < 14 { sline[sp] = b'%'; sp += 1; }
    draw_str_aa_centered(fb, &FONT_BODY_19, 233, 268, &sline[..sp], COL_CYAN, 0);

    fill_round_rect_aa(fb, 108, 300, 250, 44, 20, COL_PANEL);
    let mut gb = [0u8; 10];
    if state.gps_fix {
        let gs = fmt_u32(state.gps_sats as u32, &mut gb);
        let mut gline = [b' '; 18];
        let mut gp = 0;
        for &c in b"GPS Fix  " { gline[gp] = c; gp += 1; }
        for &c in gs { if gp < 18 { gline[gp] = c; gp += 1; } }
        for &c in b" sat" { if gp < 18 { gline[gp] = c; gp += 1; } }
        draw_str_aa_centered(fb, &FONT_BODY_19, 233, 322, &gline[..gp], COL_ACCENT, 0);
    } else {
        draw_str_aa_centered(fb, &FONT_BODY_19, 233, 322, b"GPS Searching", COL_MUTED, 0);
    }

    fill_round_rect_aa(fb, 143, 356, 180, 44, 22, COL_ACCENT_DIM);
    draw_str_aa_centered(fb, &FONT_BODY_19, 233, 378, b"Next", COL_ACCENT, 0);
}
