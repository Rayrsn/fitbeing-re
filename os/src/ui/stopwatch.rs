use super::{COL_ACCENT, COL_ACCENT_DIM, COL_BG, COL_PANEL, COL_TEXT, COL_WARN};
use crate::font::{draw_str_centered, fmt_2d};
use crate::gfx::{draw_arc_deg_aa, draw_ring_aa, fill_round_rect_aa};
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

    draw_str_centered(fb, 233, 92, b"STOPWATCH", 3, COL_TEXT);

    let mut mm = [0u8; 2];
    let mut ss = [0u8; 2];
    fmt_2d(min, &mut mm);
    fmt_2d(sec, &mut ss);
    let sw_buf = [mm[0], mm[1], b':', ss[0], ss[1], b'.', b'0' + ds];
    draw_str_centered(fb, 233, 178, &sw_buf, 6, COL_TEXT);

    let run_col = if state.sw_running { COL_WARN } else { COL_ACCENT };
    let run_lbl = if state.sw_running { b"PAUSE" as &[u8] } else { b"START" };
    fill_round_rect_aa(fb, 93, 282, 130, 50, 25, run_col);
    draw_str_centered(fb, 158, 300, run_lbl, 2, COL_BG);

    fill_round_rect_aa(fb, 243, 282, 130, 50, 25, COL_PANEL);
    draw_str_centered(fb, 308, 300, b"RESET", 2, COL_TEXT);

    fill_round_rect_aa(fb, 143, 354, 180, 44, 22, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 369, b"NEXT", 2, COL_ACCENT);
}
