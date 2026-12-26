//! Premium watchOS / Wear OS-inspired multi-screen UI (`krono-os v0.7.0`).
//! Pre-bakes radial OLED ambient glows into PSRAM so animated frames stay snappy.

mod health;
mod settings;
mod stopwatch;
mod watchface;

use crate::gfx::{copy_fb_fast, draw_dial_ticks_aa, draw_radial_bg, draw_ring_aa, fill_circle_aa, rgb565};
use crate::hal::PSRAM_BG_CACHE_ADDR;
use crate::state::{
    OsState, FACE_CHRONO, SCREEN_COUNT, SCREEN_HEALTH, SCREEN_SETTINGS, SCREEN_STOPWATCH,
    SCREEN_WATCH,
};

// Curated OLED Palette — Deep obsidian blacks, luminous accents, soft glass tints
pub const COL_BLACK: u16 = rgb565(0x00, 0x00, 0x00);
pub const COL_GLASS_TOP: u16 = rgb565(0x28, 0x2f, 0x3a);
pub const COL_GLASS_BOT: u16 = rgb565(0x16, 0x1a, 0x22);
pub const COL_RING_TRACK: u16 = rgb565(0x18, 0x20, 0x2a);
pub const COL_BEZEL: u16 = rgb565(0x1f, 0x27, 0x32);
pub const COL_EMERALD: u16 = rgb565(0x22, 0xe3, 0x9b);
pub const COL_MINT: u16 = rgb565(0x6c, 0xf2, 0xd8);
pub const COL_CYAN: u16 = rgb565(0x30, 0xb8, 0xf8);
pub const COL_SKY: u16 = rgb565(0x70, 0xde, 0xff);
pub const COL_CORAL: u16 = rgb565(0xff, 0x45, 0x62);
pub const COL_ROSE: u16 = rgb565(0xff, 0x82, 0x6c);
pub const COL_AMBER: u16 = rgb565(0xff, 0xb4, 0x28);
pub const COL_GOLD: u16 = rgb565(0xff, 0xd8, 0x6b);
pub const COL_BLUE: u16 = rgb565(0x2e, 0x88, 0xff);
pub const COL_INDIGO: u16 = rgb565(0x64, 0x5c, 0xff);
pub const COL_TEXT: u16 = rgb565(0xf8, 0xfa, 0xfc);
pub const COL_MUTED: u16 = rgb565(0x8a, 0x98, 0xaa);
pub const COL_DIM: u16 = rgb565(0x38, 0x44, 0x54);

#[inline(always)]
fn bg_slot_addr(screen_id: u8) -> usize {
    PSRAM_BG_CACHE_ADDR + ((screen_id as usize) & 3) * 0x0008_0000
}

unsafe fn ensure_bg_cached(screen_id: u8, state: &mut OsState) {
    let bit = 1u8 << (screen_id & 3);
    if (state.bg_baked_mask & bit) != 0 {
        return;
    }
    let slot = bg_slot_addr(screen_id) as *mut u16;
    match screen_id {
        SCREEN_WATCH => {
            if state.face == FACE_CHRONO {
                draw_radial_bg(slot, 233, 233, rgb565(0x16, 0x20, 0x2e), COL_BLACK, 236);
                draw_dial_ticks_aa(slot, 233, 233, 221, 14, 7, COL_TEXT, rgb565(0x4a, 0x56, 0x66));
            } else {
                draw_radial_bg(slot, 233, 210, rgb565(0x0b, 0x28, 0x24), COL_BLACK, 236);
                draw_ring_aa(slot, 233, 233, 224, 227, COL_BEZEL);
            }
        }
        SCREEN_HEALTH => {
            draw_radial_bg(slot, 233, 148, rgb565(0x34, 0x10, 0x1a), COL_BLACK, 226);
            draw_ring_aa(slot, 233, 233, 224, 227, COL_BEZEL);
        }
        SCREEN_STOPWATCH => {
            draw_radial_bg(slot, 233, 200, rgb565(0x0c, 0x22, 0x28), COL_BLACK, 230);
            draw_dial_ticks_aa(slot, 233, 233, 222, 12, 6, rgb565(0x6e, 0x80, 0x94), rgb565(0x28, 0x32, 0x40));
        }
        _ => {
            draw_radial_bg(slot, 233, 180, rgb565(0x10, 0x1d, 0x32), COL_BLACK, 232);
            draw_ring_aa(slot, 233, 233, 224, 227, COL_BEZEL);
        }
    }
    state.bg_baked_mask |= bit;
}

unsafe fn draw_page_dots(fb: *mut u16, active: u8) {
    let spacing = 18usize;
    let total_w = (SCREEN_COUNT as usize - 1) * spacing;
    let start_x = 233 - total_w / 2;
    for i in 0..SCREEN_COUNT {
        let cx = (start_x + i as usize * spacing) as i32;
        if i == active {
            fill_circle_aa(fb, cx, 428, 4, COL_TEXT);
        } else {
            fill_circle_aa(fb, cx, 428, 3, COL_DIM);
        }
    }
}

pub unsafe fn render_screen(fb_addr: u32, state: &mut OsState) {
    render_screen_id(fb_addr, state.screen, state);
}

pub unsafe fn render_screen_id(fb_addr: u32, screen_id: u8, state: &mut OsState) {
    ensure_bg_cached(screen_id, state);
    let fb = fb_addr as *mut u16;
    copy_fb_fast(fb, bg_slot_addr(screen_id) as *const u16);
    match screen_id {
        SCREEN_WATCH => watchface::draw(fb, state),
        SCREEN_HEALTH => health::draw(fb, state),
        SCREEN_STOPWATCH => stopwatch::draw(fb, state),
        _ => settings::draw(fb, state),
    }
    draw_page_dots(fb, screen_id);
}
