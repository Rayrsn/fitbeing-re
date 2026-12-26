//! Shared OS state, screen & watchface IDs, and transition helpers.

use crate::gfx::{copy_fb_fast, Tween};
use crate::hal::{
    dac_play_beep, sdma2_copy, FB_HEIGHT, FB_WIDTH, PSRAM_BACK_ADDR, PSRAM_FB_ADDR,
    PSRAM_PREV_ADDR,
};

pub const SCREEN_WATCH: u8 = 0;
pub const SCREEN_HEALTH: u8 = 1;
pub const SCREEN_STOPWATCH: u8 = 2;
pub const SCREEN_SETTINGS: u8 = 3;
pub const SCREEN_COUNT: u8 = 4;

pub const FACE_SOLAR: u8 = 0;
pub const FACE_CHRONO: u8 = 1;
pub const FACE_RINGS: u8 = 2;
pub const FACE_COUNT: u8 = 3;

#[derive(Clone, Copy)]
pub struct OsState {
    pub screen: u8,
    pub face: u8,
    pub brightness: u8,
    pub brightness_tween: Tween,
    pub motor_on: bool,
    pub sound_on: bool,
    pub bt_on: bool,
    pub battery_pct: u8,
    pub hr_bpm: u8,
    pub spo2_pct: u8,
    pub gps_fix: bool,
    pub gps_sats: u8,
    pub sw_running: bool,
    pub sw_elapsed_ds: u32,
    pub last_sec: u8,
    pub last_taps: u32,
    pub last_btns: u32,
    pub pulse_phase: i32,
    pub slide_tween: Tween,
    pub dragging: bool,
    pub drag_offset_x: i32,
    pub scrubbing_bl: bool,
    pub pressed_zone: u8, // 0 = none, 1..=8 active highlight during touch-down
    pub bg_baked_mask: u8, // bitmask for cached PSRAM radial OLED backgrounds
    pub dirty: bool,
}

pub unsafe fn snapshot_prev_frame() {
    copy_fb_fast(PSRAM_PREV_ADDR as *mut u16, PSRAM_FB_ADDR as *const u16);
}

pub unsafe fn present_backbuffer() {
    let total = (FB_WIDTH * FB_HEIGHT * 2) as u32;
    sdma2_copy(PSRAM_BACK_ADDR as u32, PSRAM_FB_ADDR as u32, total);
}

pub unsafe fn click_sound(state: &OsState, high: bool) {
    if state.sound_on {
        if high {
            dac_play_beep(8, 12, 9000);
        } else {
            dac_play_beep(12, 10, 7000);
        }
    }
}

pub unsafe fn switch_screen(state: &mut OsState, target: u8, from_right: bool) {
    if target == state.screen {
        return;
    }
    snapshot_prev_frame();
    state.screen = target;
    state.dragging = false;
    state.drag_offset_x = 0;
    state.scrubbing_bl = false;
    state.pressed_zone = 0;
    let start_x = if from_right { FB_WIDTH as i32 } else { -(FB_WIDTH as i32) };
    state.slide_tween.snap(start_x);
    state.slide_tween.start_to(0, 220);
    state.slide_tween.tick(16);
    state.dirty = true;
}
