use super::{COL_ACCENT, COL_ACCENT_DIM, COL_BG, COL_CYAN, COL_MUTED, COL_PANEL, COL_TEXT, COL_WARN};
use crate::font::{draw_str_centered, fmt_u32};
use crate::gfx::{fill_circle_aa, fill_round_rect_aa};
use crate::state::OsState;

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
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

    let mot_col = if state.motor_on { COL_WARN } else { COL_PANEL };
    let mot_txt = if state.motor_on { b"VIB ON" as &[u8] } else { b"VIB OFF" };
    fill_round_rect_aa(fb, 88, 250, 136, 48, 24, mot_col);
    draw_str_centered(fb, 156, 267, mot_txt, 2, if state.motor_on { COL_BG } else { COL_TEXT });

    let snd_col = if state.sound_on { COL_CYAN } else { COL_PANEL };
    let snd_txt = if state.sound_on { b"SND ON" as &[u8] } else { b"SND OFF" };
    fill_round_rect_aa(fb, 242, 250, 136, 48, 24, snd_col);
    draw_str_centered(fb, 310, 267, snd_txt, 2, if state.sound_on { COL_BG } else { COL_TEXT });

    fill_round_rect_aa(fb, 133, 336, 200, 48, 24, COL_ACCENT_DIM);
    draw_str_centered(fb, 233, 353, b"BACK", 2, COL_ACCENT);
}
