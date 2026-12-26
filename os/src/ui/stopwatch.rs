use super::{
    COL_AMBER, COL_BLACK, COL_EMERALD, COL_GLASS_BOT, COL_GLASS_TOP, COL_GOLD, COL_MINT,
    COL_MUTED, COL_TEXT,
};
use crate::gfx::{
    draw_gradient_arc_aa, draw_icon_centered, draw_str_aa_centered, fill_glass_circle, fmt_2d,
    rgb565, FONT_CAPTION_14, FONT_METRIC_52, FONT_TITLE_26, ICON_PAUSE_24, ICON_PLAY_24,
    ICON_RESET_22,
};
use crate::input::{ZONE_PRIMARY, ZONE_SECONDARY};
use crate::state::OsState;

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
    let total_s = state.sw_elapsed_ds / 10;
    let ds = (state.sw_elapsed_ds % 10) as u8;
    let sec = (total_s % 60) as u8;
    let min = ((total_s / 60) % 100) as u8;

    let sweep = (((state.sw_elapsed_ds % 600) as i32) * 360) / 600;
    if sweep > 0 {
        let (c0, c1) = if state.sw_running {
            (COL_EMERALD, COL_MINT)
        } else {
            (COL_AMBER, COL_GOLD)
        };
        draw_gradient_arc_aa(fb, 233, 233, 206, 6, 0, sweep, c0, c1);
    }

    draw_str_aa_centered(fb, &FONT_TITLE_26, 233, 102, b"Stopwatch", COL_TEXT, 0);

    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(min, &mut mm);
    fmt_2d(sec, &mut ss);
    let sw_buf = [mm[0], mm[1], b':', ss[0], ss[1], b'.', b'0' + ds];
    draw_str_aa_centered(fb, &FONT_METRIC_52, 233, 194, &sw_buf, COL_TEXT, 0);

    let status_txt = if state.sw_running { b"RUNNING" as &[u8] } else { b"READY" };
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 233, 236, status_txt, COL_MUTED, 2);

    // Floating glossy circular Play/Pause & Reset buttons
    let (p_top, p_bot) = if state.sw_running {
        (COL_GOLD, COL_AMBER)
    } else if state.pressed_zone == ZONE_PRIMARY {
        (COL_MINT, COL_EMERALD)
    } else {
        (COL_EMERALD, rgb565(0x0e, 0x9c, 0x6a))
    };
    fill_glass_circle(fb, 168, 314, 42, p_top, p_bot, 56);
    let p_icon = if state.sw_running { &ICON_PAUSE_24 } else { &ICON_PLAY_24 };
    draw_icon_centered(fb, p_icon, if state.sw_running { 168 } else { 170 }, 314, COL_BLACK);

    let r_top = if state.pressed_zone == ZONE_SECONDARY { rgb565(0x36, 0x40, 0x50) } else { COL_GLASS_TOP };
    fill_glass_circle(fb, 298, 314, 42, r_top, COL_GLASS_BOT, 48);
    draw_icon_centered(fb, &ICON_RESET_22, 298, 314, COL_TEXT);
}
