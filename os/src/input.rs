//! Touch tap, live horizontal drag-following, crown & button dispatch.

use crate::hal::{set_backlight, set_motor, TouchSample, FB_WIDTH};
use crate::state::{
    click_sound, snapshot_prev_frame, switch_screen, OsState, SCREEN_COUNT, SCREEN_HEALTH,
    SCREEN_SETTINGS, SCREEN_STOPWATCH, SCREEN_WATCH,
};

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
            } else {
                self.cur_x = s.x;
                let dx = (s.x as i32) - (self.down_x as i32);
                if dx.abs() >= 18 {
                    if !state.dragging {
                        snapshot_prev_frame();
                        state.dragging = true;
                        self.moved = true;
                    }
                    state.drag_offset_x = dx.clamp(-(FB_WIDTH as i32) + 4, (FB_WIDTH as i32) - 4);
                    state.dirty = true;
                }
            }
            self.prev_pressed = true;
        } else if self.prev_pressed {
            if self.moved {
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
            if (120..=346).contains(&x) && (328..=400).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_SETTINGS, true);
            }
        }
        SCREEN_HEALTH => {
            if (130..=336).contains(&x) && (344..=410).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_STOPWATCH, true);
            }
        }
        SCREEN_STOPWATCH => {
            if (85..=230).contains(&x) && (274..=340).contains(&y) {
                state.sw_running = !state.sw_running;
                click_sound(state, state.sw_running);
            } else if (238..=382).contains(&x) && (274..=340).contains(&y) {
                state.sw_running = false;
                state.sw_elapsed_ds = 0;
                click_sound(state, false);
            } else if (130..=336).contains(&x) && (344..=410).contains(&y) {
                click_sound(state, true);
                switch_screen(state, SCREEN_SETTINGS, true);
            }
        }
        SCREEN_SETTINGS => {
            if (85..=220).contains(&x) && (180..=238).contains(&y) {
                state.brightness = state.brightness.saturating_sub(20).max(20);
                state.brightness_tween.start_to(state.brightness as i32, 180);
                set_backlight(state.brightness);
                click_sound(state, false);
            } else if (246..=382).contains(&x) && (180..=238).contains(&y) {
                state.brightness = (state.brightness + 20).min(100);
                state.brightness_tween.start_to(state.brightness as i32, 180);
                set_backlight(state.brightness);
                click_sound(state, true);
            } else if (80..=228).contains(&x) && (244..=306).contains(&y) {
                state.motor_on = !state.motor_on;
                set_motor(state.motor_on);
                click_sound(state, state.motor_on);
            } else if (238..=386).contains(&x) && (244..=306).contains(&y) {
                state.sound_on = !state.sound_on;
                click_sound(state, state.sound_on);
            } else if (120..=346).contains(&x) && (326..=400).contains(&y) {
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
