use super::{
    TouchEvent, WatchAction, WatchApp, WatchOsState, WatchScreen, LONG_PRESS_DURATION,
    MUSIC_TRACKS, NUM_QUICK_CARDS, SWIPE_THRESHOLD, WORKOUT_SPORTS,
};
use crate::watchface::WatchFaceManager;
use eframe::egui::{Pos2, Rect, Vec2};
use std::time::{Duration, Instant};

impl WatchOsState {
    pub fn handle_crown_click(&mut self) -> WatchAction {
        if self.aod_dimmed {
            self.aod_dimmed = false;
            return WatchAction::ToggleAod;
        }
        self.scroll_offset = 0.0;
        self.screen = match self.screen {
            WatchScreen::WatchFace => WatchScreen::AppLauncher,
            _ => WatchScreen::WatchFace,
        };
        WatchAction::None
    }

    pub fn handle_crown_long_press(&mut self) -> WatchAction {
        if self.aod_dimmed {
            self.aod_dimmed = false;
        }
        self.screen = WatchScreen::PowerMenu;
        WatchAction::None
    }

    pub fn handle_crown_scroll(
        &mut self,
        delta: f32,
        face_mgr: &mut WatchFaceManager,
    ) -> WatchAction {
        if delta.abs() < 0.01 {
            return WatchAction::None;
        }
        self.crown_angle += delta * 0.06;
        match self.screen {
            WatchScreen::AppLauncher => {
                let max_scroll = (WatchApp::ALL.len() as f32 * 64.0 - 280.0).max(0.0);
                self.scroll_offset = (self.scroll_offset - delta * 1.4).clamp(0.0, max_scroll);
            }
            WatchScreen::Notifications => {
                let max_scroll = (self.notifications.len() as f32 * 102.0 - 220.0).max(0.0);
                self.scroll_offset = (self.scroll_offset - delta * 1.4).clamp(0.0, max_scroll);
            }
            WatchScreen::App(WatchApp::Workouts) if !self.workout_active => {
                let max_scroll = (WORKOUT_SPORTS.len() as f32 * 58.0 - 240.0).max(0.0);
                self.scroll_offset = (self.scroll_offset - delta * 1.4).clamp(0.0, max_scroll);
            }
            WatchScreen::App(WatchApp::Settings) => {
                self.scroll_offset = (self.scroll_offset - delta * 1.4).clamp(0.0, 260.0);
            }
            WatchScreen::QuickSettings => {
                self.brightness = (self.brightness + delta * 0.004).clamp(0.25, 1.0);
            }
            WatchScreen::QuickCard(idx) => {
                self.scroll_accum += delta;
                if self.scroll_accum.abs() >= 28.0 {
                    let step = if self.scroll_accum > 0.0 { -1isize } else { 1isize };
                    self.scroll_accum = 0.0;
                    let next = (idx as isize + step).rem_euclid(NUM_QUICK_CARDS as isize) as usize;
                    self.screen = WatchScreen::QuickCard(next);
                }
            }
            WatchScreen::WatchFace | WatchScreen::FacePicker => {
                self.scroll_accum += delta;
                if self.scroll_accum.abs() >= 28.0 {
                    let step = if self.scroll_accum > 0.0 { -1isize } else { 1isize };
                    self.scroll_accum = 0.0;
                    let count = face_mgr.faces.len();
                    if count > 1 {
                        let next = (face_mgr.selected_idx as isize + step)
                            .rem_euclid(count as isize) as usize;
                        face_mgr.select(next);
                        return WatchAction::FaceChanged;
                    }
                }
            }
            _ => {}
        }
        WatchAction::None
    }

    pub fn handle_second_button_click(&mut self) -> WatchAction {
        if self.aod_dimmed {
            self.aod_dimmed = false;
            return WatchAction::ToggleAod;
        }
        if self.workout_active {
            self.workout_paused = !self.workout_paused;
            self.screen = WatchScreen::App(WatchApp::Workouts);
            self.show_toast(if self.workout_paused {
                "Workout Paused"
            } else {
                "Workout Resumed"
            });
            return WatchAction::None;
        }
        self.scroll_offset = 0.0;
        self.screen = WatchScreen::App(WatchApp::Workouts);
        WatchAction::None
    }

    pub fn handle_second_button_long_press(&mut self) -> WatchAction {
        self.hud_active = !self.hud_active;
        WatchAction::ToggleHud
    }

    /// Classifies a pointer drag from `start` to `end` held for `held` into a TouchEvent.
    pub fn classify_gesture(start: Pos2, end: Pos2, held: Duration) -> TouchEvent {
        let delta = end - start;
        if delta.length() >= SWIPE_THRESHOLD {
            if delta.x.abs() > delta.y.abs() {
                if delta.x < 0.0 {
                    TouchEvent::SwipeLeft
                } else {
                    TouchEvent::SwipeRight
                }
            } else if delta.y < 0.0 {
                TouchEvent::SwipeUp
            } else {
                TouchEvent::SwipeDown
            }
        } else if held >= LONG_PRESS_DURATION {
            TouchEvent::LongPress(end)
        } else {
            TouchEvent::Tap(end)
        }
    }

    /// Handles a touch event where positions are in 466×466 watch coordinates.
    pub fn handle_touch_event(
        &mut self,
        ev: TouchEvent,
        face_mgr: &mut WatchFaceManager,
    ) -> WatchAction {
        if self.aod_dimmed {
            self.aod_dimmed = false;
            return WatchAction::ToggleAod;
        }

        if let TouchEvent::Tap(pos) | TouchEvent::LongPress(pos) = ev {
            self.tap_ripple = Some((pos, Instant::now()));
        }

        match (self.screen, ev) {
            (WatchScreen::WatchFace, TouchEvent::SwipeDown) => {
                self.scroll_offset = 0.0;
                self.screen = WatchScreen::QuickSettings;
                WatchAction::None
            }
            (WatchScreen::WatchFace, TouchEvent::SwipeUp) => {
                self.scroll_offset = 0.0;
                self.screen = WatchScreen::Notifications;
                WatchAction::None
            }
            (WatchScreen::WatchFace, TouchEvent::SwipeLeft) => {
                self.screen = WatchScreen::QuickCard(0);
                WatchAction::None
            }
            (WatchScreen::WatchFace, TouchEvent::SwipeRight) => {
                self.screen = WatchScreen::QuickCard(NUM_QUICK_CARDS - 1);
                WatchAction::None
            }
            (WatchScreen::WatchFace, TouchEvent::LongPress(_)) => {
                self.screen = WatchScreen::FacePicker;
                WatchAction::None
            }
            (WatchScreen::WatchFace, TouchEvent::Tap(pt)) => {
                // Dynamic 1 right-side circular icon regions from dial.json
                if Rect::from_min_size(Pos2::new(321.0, 109.0), Vec2::splat(80.0)).contains(pt) {
                    self.screen = WatchScreen::App(WatchApp::HeartRate);
                } else if Rect::from_min_size(Pos2::new(321.0, 201.0), Vec2::splat(80.0))
                    .contains(pt)
                {
                    self.scroll_offset = 0.0;
                    self.screen = WatchScreen::App(WatchApp::Workouts);
                } else if Rect::from_min_size(Pos2::new(321.0, 301.0), Vec2::splat(80.0))
                    .contains(pt)
                {
                    self.screen = WatchScreen::App(WatchApp::Phone);
                }
                WatchAction::None
            }
            (WatchScreen::QuickSettings, TouchEvent::SwipeUp) => {
                self.screen = WatchScreen::WatchFace;
                WatchAction::None
            }
            (WatchScreen::QuickSettings, TouchEvent::Tap(pt)) => {
                // Brightness bar at y: 318..366, x: 96..370
                if pt.y >= 306.0 && pt.y <= 376.0 && pt.x >= 90.0 && pt.x <= 376.0 {
                    self.brightness = ((pt.x - 96.0) / (370.0 - 96.0)).clamp(0.25, 1.0);
                    return WatchAction::None;
                }
                // 6 circular toggle tiles (3x2 grid)
                for i in 0..6 {
                    let col = (i % 3) as f32;
                    let row = (i / 3) as f32;
                    let c = Pos2::new(138.0 + col * 95.0, 148.0 + row * 94.0);
                    if (pt - c).length() <= 38.0 {
                        match i {
                            0 => {
                                self.dnd = !self.dnd;
                                self.show_toast(if self.dnd { "DND On" } else { "DND Off" });
                            }
                            1 => {
                                self.aod_dimmed = !self.aod_dimmed;
                                return WatchAction::ToggleAod;
                            }
                            2 => {
                                self.screen = WatchScreen::App(WatchApp::Flashlight);
                            }
                            3 => {
                                self.raise_to_wake = !self.raise_to_wake;
                                self.show_toast(if self.raise_to_wake {
                                    "Raise-to-Wake On"
                                } else {
                                    "Raise-to-Wake Off"
                                });
                            }
                            4 => {
                                self.find_phone_active = !self.find_phone_active;
                                self.show_toast(if self.find_phone_active {
                                    "Pinging Phone…"
                                } else {
                                    "Ping Stopped"
                                });
                            }
                            5 => {
                                self.hud_active = !self.hud_active;
                                return WatchAction::ToggleHud;
                            }
                            _ => {}
                        }
                        break;
                    }
                }
                WatchAction::None
            }
            (WatchScreen::Notifications, TouchEvent::SwipeDown) => {
                if self.scroll_offset <= 4.0 {
                    self.screen = WatchScreen::WatchFace;
                } else {
                    self.scroll_offset = (self.scroll_offset - 120.0).max(0.0);
                }
                WatchAction::None
            }
            (WatchScreen::Notifications, TouchEvent::SwipeUp) => {
                let max_scroll = (self.notifications.len() as f32 * 102.0 - 220.0).max(0.0);
                self.scroll_offset = (self.scroll_offset + 120.0).clamp(0.0, max_scroll);
                WatchAction::None
            }
            (WatchScreen::Notifications, TouchEvent::Tap(pt)) => {
                if !self.notifications.is_empty() && pt.y >= 384.0 && pt.y <= 436.0 {
                    self.notifications.clear();
                    self.scroll_offset = 0.0;
                    self.show_toast("Cleared");
                }
                WatchAction::None
            }
            (WatchScreen::QuickCard(idx), TouchEvent::SwipeLeft) => {
                if idx + 1 < NUM_QUICK_CARDS {
                    self.screen = WatchScreen::QuickCard(idx + 1);
                } else {
                    self.screen = WatchScreen::WatchFace;
                }
                WatchAction::None
            }
            (WatchScreen::QuickCard(idx), TouchEvent::SwipeRight) => {
                if idx > 0 {
                    self.screen = WatchScreen::QuickCard(idx - 1);
                } else {
                    self.screen = WatchScreen::WatchFace;
                }
                WatchAction::None
            }
            (WatchScreen::QuickCard(idx), TouchEvent::Tap(pt)) => {
                match idx {
                    0 => self.screen = WatchScreen::App(WatchApp::Activity),
                    1 => self.screen = WatchScreen::App(WatchApp::HeartRate),
                    2 => self.screen = WatchScreen::App(WatchApp::Weather),
                    3 => self.screen = WatchScreen::App(WatchApp::Sleep),
                    4 => {
                        if pt.y >= 260.0 && pt.y <= 345.0 {
                            if pt.x < 185.0 {
                                self.music_track_idx = (self.music_track_idx + MUSIC_TRACKS.len() - 1)
                                    % MUSIC_TRACKS.len();
                            } else if pt.x > 281.0 {
                                self.music_track_idx = (self.music_track_idx + 1) % MUSIC_TRACKS.len();
                            } else {
                                self.music_playing = !self.music_playing;
                            }
                        } else {
                            self.screen = WatchScreen::App(WatchApp::Music);
                        }
                    }
                    _ => {}
                }
                WatchAction::None
            }
            (WatchScreen::AppLauncher, TouchEvent::SwipeUp) => {
                let max_scroll = (WatchApp::ALL.len() as f32 * 64.0 - 280.0).max(0.0);
                self.scroll_offset = (self.scroll_offset + 140.0).clamp(0.0, max_scroll);
                WatchAction::None
            }
            (WatchScreen::AppLauncher, TouchEvent::SwipeDown) => {
                self.scroll_offset = (self.scroll_offset - 140.0).max(0.0);
                WatchAction::None
            }
            (WatchScreen::AppLauncher, TouchEvent::SwipeRight) => {
                self.scroll_offset = 0.0;
                self.screen = WatchScreen::WatchFace;
                WatchAction::None
            }
            (WatchScreen::AppLauncher, TouchEvent::Tap(pt)) => {
                let start_y = 92.0 - self.scroll_offset;
                for (i, app) in WatchApp::ALL.iter().enumerate() {
                    let row_y = start_y + i as f32 * 64.0;
                    if pt.y >= row_y - 26.0 && pt.y <= row_y + 26.0 && pt.x >= 58.0 && pt.x <= 408.0
                    {
                        self.scroll_offset = 0.0;
                        self.screen = WatchScreen::App(*app);
                        break;
                    }
                }
                WatchAction::None
            }
            (WatchScreen::FacePicker, TouchEvent::SwipeLeft) => {
                if !face_mgr.faces.is_empty() {
                    let next = (face_mgr.selected_idx + 1) % face_mgr.faces.len();
                    face_mgr.select(next);
                    return WatchAction::FaceChanged;
                }
                WatchAction::None
            }
            (WatchScreen::FacePicker, TouchEvent::SwipeRight) => {
                if !face_mgr.faces.is_empty() {
                    let prev = (face_mgr.selected_idx + face_mgr.faces.len() - 1)
                        % face_mgr.faces.len();
                    face_mgr.select(prev);
                    return WatchAction::FaceChanged;
                }
                WatchAction::None
            }
            (WatchScreen::FacePicker, TouchEvent::Tap(pt)) => {
                if pt.x < 110.0 && pt.y > 160.0 && pt.y < 306.0 {
                    if !face_mgr.faces.is_empty() {
                        let prev = (face_mgr.selected_idx + face_mgr.faces.len() - 1)
                            % face_mgr.faces.len();
                        face_mgr.select(prev);
                        return WatchAction::FaceChanged;
                    }
                } else if pt.x > 356.0 && pt.y > 160.0 && pt.y < 306.0 {
                    if !face_mgr.faces.is_empty() {
                        let next = (face_mgr.selected_idx + 1) % face_mgr.faces.len();
                        face_mgr.select(next);
                        return WatchAction::FaceChanged;
                    }
                } else {
                    self.screen = WatchScreen::WatchFace;
                }
                WatchAction::None
            }
            (WatchScreen::PowerMenu, TouchEvent::Tap(pt)) => {
                if pt.y >= 136.0 && pt.y <= 202.0 {
                    return WatchAction::RebootWatch;
                } else if pt.y >= 216.0 && pt.y <= 282.0 {
                    self.aod_dimmed = true;
                    self.screen = WatchScreen::WatchFace;
                    return WatchAction::ToggleAod;
                } else if pt.y >= 296.0 && pt.y <= 362.0 {
                    self.screen = WatchScreen::WatchFace;
                }
                WatchAction::None
            }
            (WatchScreen::App(app), TouchEvent::SwipeRight) => {
                self.scroll_offset = 0.0;
                self.screen = if app == WatchApp::Workouts && self.workout_active {
                    WatchScreen::WatchFace
                } else {
                    WatchScreen::AppLauncher
                };
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Flashlight), TouchEvent::Tap(_)) => {
                self.screen = WatchScreen::WatchFace;
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Workouts), TouchEvent::SwipeUp) if !self.workout_active => {
                let max_scroll = (WORKOUT_SPORTS.len() as f32 * 58.0 - 240.0).max(0.0);
                self.scroll_offset = (self.scroll_offset + 116.0).clamp(0.0, max_scroll);
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Workouts), TouchEvent::SwipeDown)
                if !self.workout_active =>
            {
                self.scroll_offset = (self.scroll_offset - 116.0).max(0.0);
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Workouts), TouchEvent::Tap(pt)) => {
                if self.workout_active {
                    if pt.y >= 296.0 && pt.y <= 364.0 {
                        if pt.x < 233.0 {
                            self.workout_paused = !self.workout_paused;
                        } else {
                            self.workout_active = false;
                            self.workout_paused = false;
                            self.workout_elapsed_secs = 0.0;
                            self.show_toast("Workout Saved");
                        }
                    }
                } else {
                    let start_y = 112.0 - self.scroll_offset;
                    for (i, _) in WORKOUT_SPORTS.iter().enumerate() {
                        let y = start_y + i as f32 * 58.0;
                        if pt.y >= y - 24.0 && pt.y <= y + 24.0 && pt.x >= 72.0 && pt.x <= 394.0 {
                            self.workout_sport_idx = i;
                            self.workout_active = true;
                            self.workout_paused = false;
                            self.workout_elapsed_secs = 0.0;
                            self.workout_last_tick = Some(Instant::now());
                            break;
                        }
                    }
                }
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::HeartRate), TouchEvent::Tap(pt)) => {
                if pt.y >= 310.0 && pt.y <= 376.0 {
                    self.hr_measuring = true;
                    self.hr_measure_started = Some(Instant::now());
                }
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Stopwatch), TouchEvent::Tap(pt)) => {
                if pt.y >= 294.0 && pt.y <= 362.0 {
                    if pt.x < 233.0 {
                        if self.sw_running {
                            self.sw_elapsed +=
                                self.sw_started.take().map(|s| s.elapsed()).unwrap_or_default();
                            self.sw_running = false;
                        } else {
                            self.sw_started = Some(Instant::now());
                            self.sw_running = true;
                        }
                    } else if self.sw_running {
                        let cur = self.current_stopwatch();
                        self.sw_laps.insert(0, cur);
                        self.sw_laps.truncate(3);
                    } else {
                        self.sw_elapsed = Duration::ZERO;
                        self.sw_laps.clear();
                    }
                }
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Timer), TouchEvent::Tap(pt)) => {
                if pt.y >= 274.0 && pt.y <= 332.0 {
                    if pt.x < 233.0 {
                        self.timer_running = !self.timer_running;
                        if self.timer_running && self.timer_remaining.is_zero() {
                            self.timer_remaining = self.timer_total;
                        }
                        self.timer_last_tick = Some(Instant::now());
                    } else {
                        self.timer_running = false;
                        self.timer_remaining = self.timer_total;
                    }
                } else if pt.y >= 346.0 && pt.y <= 398.0 {
                    let presets = [60u64, 180, 300, 600];
                    let col = ((pt.x - 73.0) / 80.0).clamp(0.0, 3.0) as usize;
                    let d = Duration::from_secs(presets[col]);
                    self.timer_total = d;
                    self.timer_remaining = d;
                    self.timer_running = false;
                }
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Music), TouchEvent::Tap(pt)) => {
                if pt.y >= 268.0 && pt.y <= 354.0 {
                    if pt.x < 180.0 {
                        self.music_track_idx =
                            (self.music_track_idx + MUSIC_TRACKS.len() - 1) % MUSIC_TRACKS.len();
                    } else if pt.x > 286.0 {
                        self.music_track_idx = (self.music_track_idx + 1) % MUSIC_TRACKS.len();
                    } else {
                        self.music_playing = !self.music_playing;
                    }
                }
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Alarm), TouchEvent::Tap(pt)) => {
                for i in 0..3 {
                    let y = 152.0 + i as f32 * 76.0;
                    if pt.y >= y - 28.0 && pt.y <= y + 28.0 {
                        self.alarms[i].2 = !self.alarms[i].2;
                        break;
                    }
                }
                WatchAction::None
            }
            (WatchScreen::App(WatchApp::Settings), TouchEvent::Tap(pt)) => {
                let y = pt.y + self.scroll_offset;
                if y >= 106.0 && y <= 156.0 {
                    self.screen = WatchScreen::FacePicker;
                } else if y >= 166.0 && y <= 216.0 {
                    self.aod_dimmed = !self.aod_dimmed;
                    return WatchAction::ToggleAod;
                } else if y >= 226.0 && y <= 276.0 {
                    self.brightness = if self.brightness > 0.85 {
                        0.45
                    } else if self.brightness > 0.6 {
                        1.0
                    } else {
                        0.72
                    };
                } else if y >= 370.0 && y <= 420.0 {
                    return WatchAction::RebootWatch;
                }
                WatchAction::None
            }
            _ => WatchAction::None,
        }
    }
}
