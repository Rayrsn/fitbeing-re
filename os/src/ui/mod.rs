//! Clean-room multi-screen watch UI renderer (`krono-os v0.4.0`).

mod health;
mod settings;
mod stopwatch;
mod watchface;

use crate::gfx::{draw_ring_aa, fill_circle_aa, rgb565};
use crate::hal::{de_fill_rect, FB_HEIGHT, FB_WIDTH};
use crate::state::{OsState, SCREEN_COUNT, SCREEN_HEALTH, SCREEN_STOPWATCH, SCREEN_WATCH};

// Palette — Krono Obsidian & Emerald
pub const COL_BG: u16 = rgb565(0x09, 0x0c, 0x10);
pub const COL_PANEL: u16 = rgb565(0x16, 0x1c, 0x24);
pub const COL_RING: u16 = rgb565(0x22, 0x2c, 0x38);
pub const COL_ACCENT: u16 = rgb565(0x14, 0xd8, 0x90);
pub const COL_ACCENT_DIM: u16 = rgb565(0x0d, 0x52, 0x3a);
pub const COL_TEXT: u16 = rgb565(0xf2, 0xf5, 0xf8);
pub const COL_MUTED: u16 = rgb565(0x88, 0x96, 0xa8);
pub const COL_WARN: u16 = rgb565(0xf0, 0xb0, 0x30);
pub const COL_CORAL: u16 = rgb565(0xf2, 0x5c, 0x6e);
pub const COL_CYAN: u16 = rgb565(0x38, 0xc8, 0xf0);
pub const COL_SLATE: u16 = rgb565(0x2a, 0x34, 0x42);

unsafe fn draw_page_dots(fb: *mut u16, active: u8) {
    let spacing = 22usize;
    let total_w = (SCREEN_COUNT as usize - 1) * spacing;
    let start_x = 233 - total_w / 2;
    for i in 0..SCREEN_COUNT {
        let cx = (start_x + i as usize * spacing) as i32;
        if i == active {
            fill_circle_aa(fb, cx, 424, 5, COL_ACCENT);
        } else {
            fill_circle_aa(fb, cx, 424, 3, COL_SLATE);
        }
    }
}

pub unsafe fn render_screen(fb_addr: u32, state: &OsState) {
    render_screen_id(fb_addr, state.screen, state);
}

pub unsafe fn render_screen_id(fb_addr: u32, screen_id: u8, state: &OsState) {
    let fb = fb_addr as *mut u16;
    de_fill_rect(fb_addr, 0, 0, FB_WIDTH, FB_HEIGHT, COL_BG);
    draw_ring_aa(fb, 233, 233, 222, 227, COL_RING);
    match screen_id {
        SCREEN_WATCH => watchface::draw(fb, state),
        SCREEN_HEALTH => health::draw(fb, state),
        SCREEN_STOPWATCH => stopwatch::draw(fb, state),
        _ => settings::draw(fb, state),
    }
    draw_page_dots(fb, screen_id);
}
