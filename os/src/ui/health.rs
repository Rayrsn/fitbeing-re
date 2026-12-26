use super::{
    COL_CORAL, COL_CYAN, COL_EMERALD, COL_GLASS_BOT, COL_GLASS_TOP, COL_MUTED, COL_RING_TRACK,
    COL_ROSE, COL_SKY, COL_TEXT,
};
use crate::gfx::{
    draw_gradient_arc_aa, draw_icon_centered, draw_ring_aa, draw_str_aa_centered,
    fill_circle_aa, fill_glass_card, fmt_u32, rgb565, sin_deg_q12, FONT_BODY_19,
    FONT_CAPTION_14, FONT_METRIC_52, FONT_TITLE_26, ICON_CHEVRON_RIGHT_18, ICON_DROP_18,
    ICON_GPS_18, ICON_HEART_36,
};
use crate::input::ZONE_PRIMARY;
use crate::state::OsState;

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
    // Outer SpO2 gradient ring
    draw_ring_aa(fb, 233, 233, 214, 218, COL_RING_TRACK);
    let spo2_sweep = ((state.spo2_pct.min(100) as i32) * 360) / 100;
    draw_gradient_arc_aa(fb, 233, 233, 216, 5, 0, spo2_sweep, COL_CYAN, COL_SKY);

    draw_str_aa_centered(fb, &FONT_TITLE_26, 233, 66, b"Health", COL_TEXT, 0);

    // Pulsing glow aura + plump Bezier heart icon
    let halo_r = 30 + ((sin_deg_q12(state.pulse_phase) * 5) >> 12);
    fill_circle_aa(fb, 233, 128, halo_r, rgb565(0x3a, 0x12, 0x1c));
    draw_icon_centered(fb, &ICON_HEART_36, 233, 128, COL_CORAL);

    // Hero BPM metric
    let mut hb = [0u8; 10];
    let hs = fmt_u32(state.hr_bpm as u32, &mut hb);
    draw_str_aa_centered(fb, &FONT_METRIC_52, 233, 190, hs, COL_TEXT, 0);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 233, 228, b"BPM", COL_ROSE, 2);

    // Twin frosted glass metric cards
    fill_glass_card(fb, 94, 248, 278, 44, 22, COL_GLASS_TOP, COL_GLASS_BOT, 38);
    draw_icon_centered(fb, &ICON_DROP_18, 124, 270, COL_CYAN);
    let mut sb = [0u8; 10];
    let ss = fmt_u32(state.spo2_pct as u32, &mut sb);
    let mut sline = [b' '; 14];
    let mut sp = 0;
    for &c in b"SpO2  " { sline[sp] = c; sp += 1; }
    for &c in ss { if sp < 14 { sline[sp] = c; sp += 1; } }
    if sp < 14 { sline[sp] = b'%'; sp += 1; }
    draw_str_aa_centered(fb, &FONT_BODY_19, 240, 270, &sline[..sp], COL_TEXT, 0);

    fill_glass_card(fb, 94, 300, 278, 44, 22, COL_GLASS_TOP, COL_GLASS_BOT, 38);
    draw_icon_centered(fb, &ICON_GPS_18, 124, 270 + 52, if state.gps_fix { COL_EMERALD } else { COL_MUTED });
    let mut gb = [0u8; 10];
    if state.gps_fix {
        let gs = fmt_u32(state.gps_sats as u32, &mut gb);
        let mut gline = [b' '; 18];
        let mut gp = 0;
        for &c in b"GPS Fix  " { gline[gp] = c; gp += 1; }
        for &c in gs { if gp < 18 { gline[gp] = c; gp += 1; } }
        for &c in b" sat" { if gp < 18 { gline[gp] = c; gp += 1; } }
        draw_str_aa_centered(fb, &FONT_BODY_19, 240, 322, &gline[..gp], COL_EMERALD, 0);
    } else {
        draw_str_aa_centered(fb, &FONT_BODY_19, 240, 322, b"GPS Searching", COL_MUTED, 0);
    }

    // Sleek Next glass pill with chevron
    let top = if state.pressed_zone == ZONE_PRIMARY { rgb565(0x1f, 0x46, 0x3e) } else { rgb565(0x14, 0x2e, 0x28) };
    fill_glass_card(fb, 148, 356, 170, 44, 22, top, COL_GLASS_BOT, 42);
    draw_str_aa_centered(fb, &FONT_BODY_19, 222, 378, b"Stopwatch", COL_EMERALD, 0);
    draw_icon_centered(fb, &ICON_CHEVRON_RIGHT_18, 292, 378, COL_EMERALD);
}
