use super::{COL_ACCENT, COL_ACCENT_DIM, COL_BG, COL_PANEL, COL_TEXT, COL_WARN};
use crate::gfx::{
    draw_arc_deg_aa, draw_ring_aa, draw_str_aa_centered, fill_round_rect_aa, fmt_2d,
    FONT_BODY_19, FONT_METRIC_52, FONT_TITLE_26,
};
use crate::state::OsState;

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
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

    draw_str_aa_centered(fb, &FONT_TITLE_26, 233, 96, b"Stopwatch", COL_TEXT, 0);

    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(min, &mut mm);
    fmt_2d(sec, &mut ss);
    let sw_buf = [mm[0], mm[1], b':', ss[0], ss[1], b'.', b'0' + ds];
    draw_str_aa_centered(fb, &FONT_METRIC_52, 233, 186, &sw_buf, COL_TEXT, 0);

    let run_col = if state.sw_running { COL_WARN } else { COL_ACCENT };
    let run_lbl = if state.sw_running { b"Pause" as &[u8] } else { b"Start" };
    fill_round_rect_aa(fb, 93, 282, 130, 50, 25, run_col);
    draw_str_aa_centered(fb, &FONT_BODY_19, 158, 307, run_lbl, COL_BG, 0);

    fill_round_rect_aa(fb, 243, 282, 130, 50, 25, COL_PANEL);
    draw_str_aa_centered(fb, &FONT_BODY_19, 308, 307, b"Reset", COL_TEXT, 0);

    fill_round_rect_aa(fb, 143, 354, 180, 44, 22, COL_ACCENT_DIM);
    draw_str_aa_centered(fb, &FONT_BODY_19, 233, 376, b"Next", COL_ACCENT, 0);
}
