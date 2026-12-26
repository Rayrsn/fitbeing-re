//! Touch tap, tactile press highlight, scrubbable brightness slider,
//! live horizontal drag-following, crown & button dispatch.

use crate::hal::{set_backlight, set_motor, TouchSample, FB_WIDTH};
use crate::state::{
    click_sound, snapshot_prev_frame, switch_screen, OsState, FACE_COUNT, SCREEN_COUNT,
    SCREEN_HEALTH, SCREEN_SETTINGS, SCREEN_STOPWATCH, SCREEN_WATCH,
};

pub const ZONE_NONE: u8 = 0;
pub const ZONE_PRIMARY: u8 = 1;
pub const ZONE_SECONDARY: u8 = 2;
pub const ZONE_TILE_1: u8 = 3;
pub const ZONE_TILE_2: u8 = 4;
pub const ZONE_TILE_3: u8 = 5;
pub const ZONE_TILE_4: u8 = 6;
pub const ZONE_DONE: u8 = 7;

fn hit_zone(state: &OsState, x: u16, y: u16) -> u8 {
    match state.screen {
        SCREEN_WATCH => {
            if (270..=366).contains(&x) && (304..=398).contains(&y) {
                ZONE_PRIMARY // Settings gear complication
            } else if (176..=290).contains(&x) && (304..=398).contains(&y) {
                ZONE_SECONDARY // Heart rate complication -> Sensors
            } else if (150..=316).contains(&x) && (56..=126).contains(&y) {
                ZONE_TILE_4 // Top pill cycles watchface
            } else {
                ZONE_NONE
            }
        }
        SCREEN_HEALTH => {
            if (138..=328).contains(&x) && (352..=406).contains(&y) {
                ZONE_PRIMARY
            } else {
                ZONE_NONE
            }
        }
        SCREEN_STOPWATCH => {
            if (120..=214).contains(&x) && (268..=358).contains(&y) {
                ZONE_PRIMARY // Play/Pause circle
            } else if (252..=346).contains(&x) && (268..=358).contains(&y) {
                ZONE_SECONDARY // Reset circle
            } else {
                ZONE_NONE
            }
        }
        SCREEN_SETTINGS => {
            if (96..=226).contains(&x) && (170..=248).contains(&y) {
                ZONE_TILE_1 // Vibrate
            } else if (240..=370).contains(&x) && (170..=248).contains(&y) {
                ZONE_TILE_2 // Sound
            } else if (96..=226).contains(&x) && (258..=336).contains(&y) {
                ZONE_TILE_3 // Bluetooth indicator toggle
            } else if (240..=370).contains(&x) && (258..=336).contains(&y) {
                ZONE_TILE_4 // Watchface switcher
            } else if (150..=316).contains(&x) && (346..=398).contains(&y) {
                ZONE_DONE
            } else {
                ZONE_NONE
            }
        }
        _ => ZONE_NONE,
    }
}

fn on_brightness_slider(x: u16, y: u16) -> bool {
    (82..=384).contains(&x) && (98..=158).contains(&y)
}

unsafe fn set_brightness_from_x(state: &mut OsState, x: u16) {
    // Slider track spans x = 96..=370 (width 274)
    let clamped = (x as i32).clamp(96, 370);
    let pct = 20 + (((clamped - 96) * 80) / 274);
    let rounded = (((pct + 2) / 5) * 5).clamp(20, 100) as u8;
    if rounded != state.brightness {
        state.brightness = rounded;
        state.brightness_tween.snap(rounded as i32);
        set_backlight(rounded);
        state.dirty = true;
    }
}

pub struct TouchTracker {
    prev_pressed: bool,
    down_x: u16,
    down_y: u16,
    cur_x: u16,
    moved: bool,
}

impl TouchTracker {
    pub const fn new() -> Self {
        Self { prev_pressed: false, down_x: 0, down_y: 0, cur_x: 0, moved: false }
    }

    pub unsafe fn process(&mut self, s: TouchSample, state: &mut OsState, tap_count: u32) {
        if s.pressed {
            if !self.prev_pressed {
                self.down_x = s.x;
                self.down_y = s.y;
                self.cur_x = s.x;
                self.moved = false;
                if state.screen == SCREEN_SETTINGS && on_brightness_slider(s.x, s.y) {
                    state.scrubbing_bl = true;
                    set_brightness_from_x(state, s.x);
                } else {
                    let z = hit_zone(state, s.x, s.y);
                    if z != state.pressed_zone {
                        state.pressed_zone = z;
                        state.dirty = true;
                    }
                }
            } else if state.scrubbing_bl {
                set_brightness_from_x(state, s.x);
            } else {
                self.cur_x = s.x;
                let dx = (s.x as i32) - (self.down_x as i32);
                if dx.abs() >= 18 {
                    if !state.dragging {
                        snapshot_prev_frame();
                        state.dragging = true;
                        state.pressed_zone = ZONE_NONE;
                        self.moved = true;
                    }
                    state.drag_offset_x = dx.clamp(-(FB_WIDTH as i32) + 4, (FB_WIDTH as i32) - 4);
                    state.dirty = true;
                }
            }
            self.prev_pressed = true;
        } else if self.prev_pressed {
            state.pressed_zone = ZONE_NONE;
            if state.scrubbing_bl {
                state.scrubbing_bl = false;
                click_sound(state, true);
                state.dirty = true;
            } else if self.moved {
                let dx = (self.cur_x as i32) - (self.down_x as i32);
                state.dragging = false;
                state.drag_offset_x = 0;
                if dx <= -55 {
                    state.screen = (state.screen + 1) % SCREEN_COUNT;
                    state.slide_tween.snap(FB_WIDTH as i32 + dx);
                    state.slide_tween.start_to(0, 200);
                    click_sound(state, true);
                } else if dx >= 55 {
                    state.screen = if state.screen == 0 {
                        SCREEN_COUNT - 1
                    } else {
                        state.screen - 1
                    };
                    state.slide_tween.snap(-(FB_WIDTH as i32) + dx);
                    state.slide_tween.start_to(0, 200);
                    click_sound(state, false);
                } else {
                    state.slide_tween.snap(0);
                }
                state.dirty = true;
            } else {
                handle_tap(state, self.down_x, self.down_y, tap_count);
            }
            self.prev_pressed = false;
            self.moved = false;
        }
    }
}

pub unsafe fn handle_tap(state: &mut OsState, x: u16, y: u16, tap_count: u32) {
    state.last_taps = tap_count;
    state.dirty = true;
    match state.screen {
        SCREEN_WATCH => {
            if (270..=366).contains(&x) && (304..=398).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_SETTINGS, true);
            } else if (176..=290).contains(&x) && (304..=398).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_HEALTH, true);
            } else if (150..=316).contains(&x) && (56..=126).contains(&y) {
                state.face = (state.face + 1) % FACE_COUNT;
                state.bg_baked_mask &= !(1 << SCREEN_WATCH);
                click_sound(state, true);
            }
        }
        SCREEN_HEALTH => {
            if (138..=328).contains(&x) && (352..=406).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_STOPWATCH, true);
            }
        }
        SCREEN_STOPWATCH => {
            if (120..=214).contains(&x) && (268..=358).contains(&y) {
                state.sw_running = !state.sw_running;
                click_sound(state, state.sw_running);
            } else if (252..=346).contains(&x) && (268..=358).contains(&y) {
                state.sw_running = false;
                state.sw_elapsed_ds = 0;
                click_sound(state, false);
            }
        }
        SCREEN_SETTINGS => {
            if (96..=226).contains(&x) && (170..=248).contains(&y) {
                state.motor_on = !state.motor_on;
                set_motor(state.motor_on);
                click_sound(state, state.motor_on);
            } else if (240..=370).contains(&x) && (170..=248).contains(&y) {
                state.sound_on = !state.sound_on;
                click_sound(state, state.sound_on);
            } else if (96..=226).contains(&x) && (258..=336).contains(&y) {
                state.bt_on = !state.bt_on;
                click_sound(state, state.bt_on);
            } else if (240..=370).contains(&x) && (258..=336).contains(&y) {
                state.face = (state.face + 1) % FACE_COUNT;
                state.bg_baked_mask &= !(1 << SCREEN_WATCH);
                click_sound(state, true);
            } else if (150..=316).contains(&x) && (346..=398).contains(&y) {
                click_sound(state, false);
                switch_screen(state, SCREEN_WATCH, false);
            }
        }
        _ => switch_screen(state, SCREEN_WATCH, false),
    }
}

pub unsafe fn on_crown_button(state: &mut OsState, btn_count: u32) {
    state.last_btns = btn_count;
    click_sound(state, true);
    if state.screen == SCREEN_WATCH {
        switch_screen(state, SCREEN_HEALTH, true);
    } else {
        switch_screen(state, SCREEN_WATCH, false);
    }
}

pub unsafe fn on_side_button(state: &mut OsState, btn_count: u32) {
    state.last_btns = btn_count;
    if state.screen == SCREEN_STOPWATCH {
        state.sw_running = !state.sw_running;
        click_sound(state, state.sw_running);
        state.dirty = true;
    } else {
        click_sound(state, true);
        switch_screen(state, SCREEN_STOPWATCH, true);
    }
}

pub unsafe fn on_crown_scroll(state: &mut OsState) {
    if state.screen == SCREEN_SETTINGS {
        let next_bl = if state.brightness >= 100 { 20 } else { state.brightness + 20 };
        state.brightness = next_bl;
        state.brightness_tween.start_to(next_bl as i32, 160);
        set_backlight(next_bl);
        state.dirty = true;
    } else {
        let next_s = (state.screen + 1) % SCREEN_COUNT;
        switch_screen(state, next_s, true);
    }
    click_sound(state, true);
}
