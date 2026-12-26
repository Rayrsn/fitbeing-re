use super::{
    COL_AMBER, COL_BLACK, COL_BLUE, COL_CYAN, COL_EMERALD, COL_GLASS_BOT, COL_GLASS_TOP,
    COL_GOLD, COL_INDIGO, COL_MINT, COL_SKY, COL_TEXT,
};
use crate::gfx::{
    draw_icon_centered, draw_str_aa_centered, fill_glass_card, fmt_u32, rgb565, FONT_BODY_19,
    FONT_CAPTION_14, FONT_TITLE_26, ICON_BT_16, ICON_FACE_22, ICON_SOUND_22, ICON_SUN_22,
    ICON_VIBRATE_22,
};
use crate::input::{ZONE_DONE, ZONE_TILE_1, ZONE_TILE_2, ZONE_TILE_3, ZONE_TILE_4};
use crate::state::{OsState, FACE_CHRONO, FACE_RINGS};

pub unsafe fn draw(fb: *mut u16, state: &OsState) {
    draw_str_aa_centered(fb, &FONT_TITLE_26, 233, 66, b"Control", COL_TEXT, 0);

    // Full-width scrubbable glass brightness slider pill with Sun icon
    let shown_bl = state.brightness_tween.value_spring().clamp(20, 100) as usize;
    fill_glass_card(fb, 92, 104, 282, 46, 23, COL_GLASS_TOP, COL_GLASS_BOT, 44);
    let fill_w = (shown_bl * 274) / 100;
    if fill_w > 0 {
        fill_glass_card(
            fb,
            96,
            108,
            fill_w.max(40),
            38,
            19,
            COL_TEXT,
            rgb565(0xc8, 0xd4, 0xe0),
            30,
        );
    }
    draw_icon_centered(fb, &ICON_SUN_22, 120, 127, rgb565(0x28, 0x30, 0x3a));
    let mut pb = [0u8; 10];
    let ps = fmt_u32(state.brightness as u32, &mut pb);
    let mut bl_txt = [b' '; 6];
    let mut pos = 0;
    for &c in ps { bl_txt[pos] = c; pos += 1; }
    bl_txt[pos] = b'%';
    pos += 1;
    let pct_col = if shown_bl > 88 { COL_BLACK } else { COL_TEXT };
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 340, 127, &bl_txt[..pos], pct_col, 0);

    // 2×2 glossy Apple Watch-style squircle quick toggles
    // Top-left: Vibrate (amber glow when active)
    let (v_top, v_bot, v_fg) = if state.motor_on {
        (COL_GOLD, COL_AMBER, COL_BLACK)
    } else if state.pressed_zone == ZONE_TILE_1 {
        (rgb565(0x36, 0x3e, 0x4c), COL_GLASS_BOT, COL_TEXT)
    } else {
        (COL_GLASS_TOP, COL_GLASS_BOT, COL_TEXT)
    };
    fill_glass_card(fb, 98, 170, 128, 76, 24, v_top, v_bot, 46);
    draw_icon_centered(fb, &ICON_VIBRATE_22, 162, 198, v_fg);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 162, 226, b"Vibrate", v_fg, 0);

    // Top-right: Sound (cyan glow when active)
    let (s_top, s_bot, s_fg) = if state.sound_on {
        (COL_SKY, COL_CYAN, COL_BLACK)
    } else if state.pressed_zone == ZONE_TILE_2 {
        (rgb565(0x36, 0x3e, 0x4c), COL_GLASS_BOT, COL_TEXT)
    } else {
        (COL_GLASS_TOP, COL_GLASS_BOT, COL_TEXT)
    };
    fill_glass_card(fb, 240, 170, 128, 76, 24, s_top, s_bot, 46);
    draw_icon_centered(fb, &ICON_SOUND_22, 304, 198, s_fg);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 304, 226, b"Sound", s_fg, 0);

    // Bottom-left: Bluetooth (blue glow when active)
    let (b_top, b_bot, b_fg) = if state.bt_on {
        (COL_CYAN, COL_BLUE, COL_BLACK)
    } else if state.pressed_zone == ZONE_TILE_3 {
        (rgb565(0x36, 0x3e, 0x4c), COL_GLASS_BOT, COL_TEXT)
    } else {
        (COL_GLASS_TOP, COL_GLASS_BOT, COL_TEXT)
    };
    fill_glass_card(fb, 98, 258, 128, 76, 24, b_top, b_bot, 46);
    draw_icon_centered(fb, &ICON_BT_16, 304 - 142, 286, b_fg);
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 162, 314, b"Bluetooth", b_fg, 0);

    // Bottom-right: Watchface picker (indigo/emerald tint)
    let f_top = if state.pressed_zone == ZONE_TILE_4 { COL_MINT } else { COL_INDIGO };
    let f_bot = if state.pressed_zone == ZONE_TILE_4 { COL_EMERALD } else { rgb565(0x34, 0x2f, 0xa8) };
    fill_glass_card(fb, 240, 258, 128, 76, 24, f_top, f_bot, 48);
    draw_icon_centered(fb, &ICON_FACE_22, 304, 286, COL_TEXT);
    let f_lbl: &[u8] = match state.face {
        FACE_CHRONO => b"Chrono",
        FACE_RINGS => b"Rings",
        _ => b"Solar",
    };
    draw_str_aa_centered(fb, &FONT_CAPTION_14, 304, 314, f_lbl, COL_TEXT, 0);

    // Sleek Done pill
    let d_top = if state.pressed_zone == ZONE_DONE { rgb565(0x28, 0x52, 0x48) } else { rgb565(0x16, 0x30, 0x2a) };
    fill_glass_card(fb, 158, 352, 150, 44, 22, d_top, COL_GLASS_BOT, 44);
    draw_str_aa_centered(fb, &FONT_BODY_19, 233, 374, b"Done", COL_EMERALD, 0);
}
