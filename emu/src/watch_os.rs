use crate::watchface::{WatchFaceManager, FACE_SIZE};
use chrono::Local;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind,
    TextureHandle, Vec2,
};
use std::time::{Duration, Instant};

const NUM_QUICK_CARDS: usize = 5;
const SWIPE_THRESHOLD: f32 = 24.0;
const LONG_PRESS_DURATION: Duration = Duration::from_millis(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchApp {
    Workouts,
    Activity,
    HeartRate,
    SpO2,
    Stress,
    Sleep,
    Weather,
    Phone,
    Music,
    Timer,
    Stopwatch,
    Alarm,
    Flashlight,
    Settings,
}

impl WatchApp {
    pub const ALL: &'static [WatchApp] = &[
        WatchApp::Workouts,
        WatchApp::Activity,
        WatchApp::HeartRate,
        WatchApp::SpO2,
        WatchApp::Stress,
        WatchApp::Sleep,
        WatchApp::Weather,
        WatchApp::Phone,
        WatchApp::Music,
        WatchApp::Timer,
        WatchApp::Stopwatch,
        WatchApp::Alarm,
        WatchApp::Flashlight,
        WatchApp::Settings,
    ];

    pub fn name(self) -> &'static str {
        match self {
            WatchApp::Workouts => "Workouts",
            WatchApp::Activity => "Activity",
            WatchApp::HeartRate => "Heart Rate",
            WatchApp::SpO2 => "SpO2",
            WatchApp::Stress => "Stress",
            WatchApp::Sleep => "Sleep",
            WatchApp::Weather => "Weather",
            WatchApp::Phone => "Phone",
            WatchApp::Music => "Music",
            WatchApp::Timer => "Timer",
            WatchApp::Stopwatch => "Stopwatch",
            WatchApp::Alarm => "Alarm",
            WatchApp::Flashlight => "Flashlight",
            WatchApp::Settings => "Settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            WatchApp::Workouts => "RUN",
            WatchApp::Activity => "ACT",
            WatchApp::HeartRate => "HR",
            WatchApp::SpO2 => "O2",
            WatchApp::Stress => "STR",
            WatchApp::Sleep => "SLP",
            WatchApp::Weather => "WTH",
            WatchApp::Phone => "TEL",
            WatchApp::Music => "MUS",
            WatchApp::Timer => "TMR",
            WatchApp::Stopwatch => "SW",
            WatchApp::Alarm => "ALM",
            WatchApp::Flashlight => "LIT",
            WatchApp::Settings => "SET",
        }
    }

    pub fn color(self) -> Color32 {
        match self {
            WatchApp::Workouts => Color32::from_rgb(163, 230, 53),
            WatchApp::Activity => Color32::from_rgb(244, 63, 94),
            WatchApp::HeartRate => Color32::from_rgb(239, 68, 68),
            WatchApp::SpO2 => Color32::from_rgb(56, 189, 248),
            WatchApp::Stress => Color32::from_rgb(45, 212, 191),
            WatchApp::Sleep => Color32::from_rgb(129, 140, 248),
            WatchApp::Weather => Color32::from_rgb(96, 165, 250),
            WatchApp::Phone => Color32::from_rgb(52, 211, 153),
            WatchApp::Music => Color32::from_rgb(251, 113, 133),
            WatchApp::Timer => Color32::from_rgb(251, 146, 60),
            WatchApp::Stopwatch => Color32::from_rgb(250, 204, 21),
            WatchApp::Alarm => Color32::from_rgb(245, 158, 11),
            WatchApp::Flashlight => Color32::from_rgb(241, 245, 249),
            WatchApp::Settings => Color32::from_rgb(148, 163, 184),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchScreen {
    WatchFace,
    QuickSettings,
    Notifications,
    QuickCard(usize),
    AppLauncher,
    App(WatchApp),
    FacePicker,
    PowerMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchAction {
    None,
    ToggleHud,
    RebootWatch,
    FaceChanged,
    ToggleAod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchEvent {
    Tap(Pos2),
    LongPress(Pos2),
    SwipeUp,
    SwipeDown,
    SwipeLeft,
    SwipeRight,
}

#[derive(Debug, Clone)]
pub struct NotificationItem {
    pub app: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    pub time: &'static str,
    pub color: Color32,
}

const WORKOUT_SPORTS: &[&str] = &[
    "Outdoor Run",
    "Walking",
    "Cycling",
    "HIIT",
    "Swimming",
    "Yoga",
];

const MUSIC_TRACKS: &[(&str, &str)] = &[
    ("Midnight Pulse", "Krono Synth"),
    ("Horizon Drive", "Neon Echo"),
    ("Orbit 466", "Zeblaze Audio"),
];

pub struct WatchOsState {
    pub screen: WatchScreen,
    pub crown_angle: f32,
    pub brightness: f32,
    pub dnd: bool,
    pub raise_to_wake: bool,
    pub find_phone_active: bool,
    pub aod_dimmed: bool,
    pub hud_active: bool,
    pub scroll_offset: f32,
    pub notifications: Vec<NotificationItem>,
    // Touch ripple
    tap_ripple: Option<(Pos2, Instant)>,
    // Workout state
    pub workout_active: bool,
    pub workout_paused: bool,
    pub workout_sport_idx: usize,
    pub workout_elapsed_secs: f32,
    workout_last_tick: Option<Instant>,
    // Heart rate
    pub heart_bpm: u32,
    pub hr_measuring: bool,
    hr_measure_started: Option<Instant>,
    // Stopwatch
    pub sw_running: bool,
    pub sw_elapsed: Duration,
    sw_started: Option<Instant>,
    pub sw_laps: Vec<Duration>,
    // Timer
    pub timer_running: bool,
    pub timer_total: Duration,
    pub timer_remaining: Duration,
    timer_last_tick: Option<Instant>,
    // Music
    pub music_playing: bool,
    pub music_track_idx: usize,
    // Alarms
    pub alarms: [(u8, u8, bool); 3],
    // Scroll accumulation for face/card stepping
    scroll_accum: f32,
    // Toast banner
    toast: Option<(String, Instant)>,
}

impl Default for WatchOsState {
    fn default() -> Self {
        Self::new()
    }
}

impl WatchOsState {
    pub fn new() -> Self {
        Self {
            screen: WatchScreen::WatchFace,
            crown_angle: 0.0,
            brightness: 1.0,
            dnd: false,
            raise_to_wake: true,
            find_phone_active: false,
            aod_dimmed: false,
            hud_active: false,
            scroll_offset: 0.0,
            notifications: vec![
                NotificationItem {
                    app: "Krono BLE",
                    title: "Watch Connected",
                    body: "Paired with companion app via BLE GATT.",
                    time: "Now",
                    color: Color32::from_rgb(52, 211, 153),
                },
                NotificationItem {
                    app: "System",
                    title: "Kriki OS V1.0.6",
                    body: "Virtual ATS3085S boot complete. GPU ready.",
                    time: "1m",
                    color: Color32::from_rgb(56, 189, 248),
                },
                NotificationItem {
                    app: "Activity",
                    title: "Step Goal Progress",
                    body: "6,420 / 8,000 steps reached today.",
                    time: "18m",
                    color: Color32::from_rgb(163, 230, 53),
                },
            ],
            tap_ripple: None,
            workout_active: false,
            workout_paused: false,
            workout_sport_idx: 0,
            workout_elapsed_secs: 0.0,
            workout_last_tick: None,
            heart_bpm: 72,
            hr_measuring: false,
            hr_measure_started: None,
            sw_running: false,
            sw_elapsed: Duration::ZERO,
            sw_started: None,
            sw_laps: Vec::new(),
            timer_running: false,
            timer_total: Duration::from_secs(60),
            timer_remaining: Duration::from_secs(60),
            timer_last_tick: None,
            music_playing: false,
            music_track_idx: 0,
            alarms: [(7, 0, true), (8, 30, false), (22, 0, true)],
            scroll_accum: 0.0,
            toast: None,
        }
    }

    pub fn reset(&mut self) {
        let hud = self.hud_active;
        *self = Self::new();
        self.hud_active = hud;
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn needs_animation_repaint(&self) -> bool {
        if self.sw_running
            || self.timer_running
            || (self.workout_active && !self.workout_paused)
            || self.hr_measuring
            || self.find_phone_active
            || self.screen == WatchScreen::App(WatchApp::HeartRate)
            || self.screen == WatchScreen::QuickCard(1)
        {
            return true;
        }
        if let Some((_, t)) = self.tap_ripple {
            if t.elapsed() < Duration::from_millis(320) {
                return true;
            }
        }
        if let Some((_, t)) = &self.toast {
            if t.elapsed() < Duration::from_millis(1600) {
                return true;
            }
        }
        false
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        if self.workout_active && !self.workout_paused {
            if let Some(last) = self.workout_last_tick {
                self.workout_elapsed_secs += last.elapsed().as_secs_f32();
            }
            self.workout_last_tick = Some(now);
        } else {
            self.workout_last_tick = None;
        }

        if self.hr_measuring {
            if let Some(started) = self.hr_measure_started {
                let secs = started.elapsed().as_secs_f32();
                self.heart_bpm = (68.0 + (secs * 3.1).sin() * 6.0 + secs.min(4.0) * 1.5) as u32;
                if secs >= 4.0 {
                    self.hr_measuring = false;
                    self.hr_measure_started = None;
                    self.show_toast(format!("HR: {} bpm", self.heart_bpm));
                }
            }
        }

        if self.timer_running {
            if let Some(last) = self.timer_last_tick {
                let dt = last.elapsed();
                if dt >= self.timer_remaining {
                    self.timer_remaining = Duration::ZERO;
                    self.timer_running = false;
                    self.show_toast("Timer Done!");
                } else {
                    self.timer_remaining -= dt;
                }
            }
            self.timer_last_tick = Some(now);
        } else {
            self.timer_last_tick = None;
        }

        if let Some((_, t)) = self.tap_ripple {
            if t.elapsed() >= Duration::from_millis(350) {
                self.tap_ripple = None;
            }
        }
        if let Some((_, t)) = &self.toast {
            if t.elapsed() >= Duration::from_millis(1600) {
                self.toast = None;
            }
        }
    }

    pub fn current_stopwatch(&self) -> Duration {
        if self.sw_running {
            self.sw_elapsed + self.sw_started.map(|s| s.elapsed()).unwrap_or_default()
        } else {
            self.sw_elapsed
        }
    }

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

    pub fn draw_screen(
        &self,
        p: &Painter,
        center: Pos2,
        screen_r: f32,
        face_mgr: &WatchFaceManager,
        face_tex: &Option<TextureHandle>,
        face_fade: f32,
        battery_pct: u8,
    ) {
        let scale = (screen_r * 2.0) / FACE_SIZE as f32;
        let to_screen = |wx: f32, wy: f32| -> Pos2 {
            Pos2::new(
                center.x + (wx - FACE_SIZE as f32 * 0.5) * scale,
                center.y + (wy - FACE_SIZE as f32 * 0.5) * scale,
            )
        };
        let s = |v: f32| v * scale;

        match self.screen {
            WatchScreen::WatchFace => {
                if let Some(tex) = face_tex {
                    let fb_rect = Rect::from_center_size(center, Vec2::splat(screen_r * 2.0));
                    p.image(
                        tex.id(),
                        fb_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_white_alpha((face_fade * 255.0) as u8),
                    );
                }
            }
            WatchScreen::FacePicker => {
                if let Some(tex) = face_tex {
                    let thumb_rect =
                        Rect::from_center_size(to_screen(233.0, 214.0), Vec2::splat(screen_r * 1.24));
                    p.image(
                        tex.id(),
                        thumb_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    p.circle_stroke(
                        to_screen(233.0, 214.0),
                        screen_r * 0.62,
                        Stroke::new(2.0_f32, Color32::from_rgb(52, 211, 153)),
                    );
                }
                p.text(
                    to_screen(233.0, 56.0),
                    Align2::CENTER_CENTER,
                    "SELECT FACE",
                    FontId::proportional(s(20.0)),
                    Color32::from_rgb(148, 163, 184),
                );
                p.text(
                    to_screen(54.0, 214.0),
                    Align2::CENTER_CENTER,
                    "‹",
                    FontId::proportional(s(62.0)),
                    Color32::WHITE,
                );
                p.text(
                    to_screen(412.0, 214.0),
                    Align2::CENTER_CENTER,
                    "›",
                    FontId::proportional(s(62.0)),
                    Color32::WHITE,
                );
                let label = face_mgr.active_label();
                let short = if label.len() > 26 {
                    format!("{}…", &label[..25])
                } else {
                    label.to_string()
                };
                p.text(
                    to_screen(233.0, 386.0),
                    Align2::CENTER_CENTER,
                    short,
                    FontId::proportional(s(19.0)),
                    Color32::WHITE,
                );
                p.text(
                    to_screen(233.0, 418.0),
                    Align2::CENTER_CENTER,
                    "Tap center to apply · Scroll/Swipe",
                    FontId::proportional(s(14.0)),
                    Color32::from_rgb(52, 211, 153),
                );
            }
            WatchScreen::QuickSettings => {
                p.circle_filled(center, screen_r, Color32::from_rgb(9, 12, 18));
                // Status row
                p.text(
                    to_screen(233.0, 66.0),
                    Align2::CENTER_CENTER,
                    format!("BT ON   ·   {battery_pct}%"),
                    FontId::monospace(s(17.0)),
                    Color32::from_rgb(148, 163, 184),
                );
                let tiles: [(&str, bool, Color32); 6] = [
                    ("DND", self.dnd, Color32::from_rgb(129, 140, 248)),
                    ("AOD", self.aod_dimmed, Color32::from_rgb(250, 204, 21)),
                    ("TORCH", false, Color32::from_rgb(241, 245, 249)),
                    ("WAKE", self.raise_to_wake, Color32::from_rgb(52, 211, 153)),
                    ("FIND", self.find_phone_active, Color32::from_rgb(56, 189, 248)),
                    ("HUD", self.hud_active, Color32::from_rgb(251, 146, 60)),
                ];
                for (i, (label, on, col)) in tiles.iter().enumerate() {
                    let c_idx = (i % 3) as f32;
                    let r_idx = (i / 3) as f32;
                    let c = to_screen(138.0 + c_idx * 95.0, 148.0 + r_idx * 94.0);
                    let bg = if *on { *col } else { Color32::from_rgb(30, 38, 52) };
                    let fg = if *on { Color32::BLACK } else { Color32::WHITE };
                    p.circle_filled(c, s(34.0), bg);
                    p.text(c, Align2::CENTER_CENTER, *label, FontId::proportional(s(15.0)), fg);
                }
                // Brightness bar
                let bar = Rect::from_min_max(to_screen(96.0, 326.0), to_screen(370.0, 358.0));
                p.rect_filled(bar, CornerRadius::same(12), Color32::from_rgb(30, 38, 52));
                let fill_w = bar.width() * self.brightness.clamp(0.0, 1.0);
                let fill = Rect::from_min_size(bar.min, Vec2::new(fill_w, bar.height()));
                p.rect_filled(fill, CornerRadius::same(12), Color32::from_rgb(250, 204, 21));
                p.text(
                    to_screen(233.0, 342.0),
                    Align2::CENTER_CENTER,
                    format!("☀ {:.0}%", self.brightness * 100.0),
                    FontId::proportional(s(16.0)),
                    Color32::from_rgb(15, 23, 42),
                );
                p.text(
                    to_screen(233.0, 404.0),
                    Align2::CENTER_CENTER,
                    "Swipe up to close",
                    FontId::proportional(s(14.0)),
                    Color32::from_rgb(100, 116, 139),
                );
            }
            WatchScreen::Notifications => {
                p.circle_filled(center, screen_r, Color32::from_rgb(6, 8, 12));
                p.text(
                    to_screen(233.0, 52.0),
                    Align2::CENTER_CENTER,
                    format!("Notifications ({})", self.notifications.len()),
                    FontId::proportional(s(20.0)),
                    Color32::WHITE,
                );
                if self.notifications.is_empty() {
                    p.text(
                        center,
                        Align2::CENTER_CENTER,
                        "No notifications",
                        FontId::proportional(s(22.0)),
                        Color32::from_rgb(100, 116, 139),
                    );
                } else {
                    let start_y = 92.0 - self.scroll_offset;
                    for (i, n) in self.notifications.iter().enumerate() {
                        let y = start_y + i as f32 * 102.0;
                        if y + 90.0 < 60.0 || y > 400.0 {
                            continue;
                        }
                        let card = Rect::from_min_max(to_screen(62.0, y), to_screen(404.0, y + 88.0));
                        p.rect_filled(card, CornerRadius::same(12), Color32::from_rgb(20, 26, 36));
                        p.circle_filled(to_screen(82.0, y + 22.0), s(6.0), n.color);
                        p.text(
                            to_screen(96.0, y + 22.0),
                            Align2::LEFT_CENTER,
                            n.app,
                            FontId::proportional(s(15.0)),
                            n.color,
                        );
                        p.text(
                            to_screen(390.0, y + 22.0),
                            Align2::RIGHT_CENTER,
                            n.time,
                            FontId::proportional(s(13.0)),
                            Color32::from_rgb(148, 163, 184),
                        );
                        p.text(
                            to_screen(78.0, y + 46.0),
                            Align2::LEFT_CENTER,
                            n.title,
                            FontId::proportional(s(17.0)),
                            Color32::WHITE,
                        );
                        p.text(
                            to_screen(78.0, y + 68.0),
                            Align2::LEFT_CENTER,
                            n.body,
                            FontId::proportional(s(13.5)),
                            Color32::from_rgb(148, 163, 184),
                        );
                    }
                    let clr = Rect::from_min_max(to_screen(153.0, 386.0), to_screen(313.0, 426.0));
                    p.rect_filled(clr, CornerRadius::same(16), Color32::from_rgb(38, 46, 62));
                    p.text(
                        clr.center(),
                        Align2::CENTER_CENTER,
                        "Clear All",
                        FontId::proportional(s(16.0)),
                        Color32::WHITE,
                    );
                }
            }
            WatchScreen::QuickCard(idx) => {
                p.circle_filled(center, screen_r, Color32::from_rgb(8, 11, 16));
                match idx {
                    0 => {
                        draw_activity_rings(p, center, s(112.0), s(16.0), 0.80, 0.64, 0.72);
                        p.text(
                            to_screen(233.0, 218.0),
                            Align2::CENTER_CENTER,
                            "6,420",
                            FontId::proportional(s(40.0)),
                            Color32::WHITE,
                        );
                        p.text(
                            to_screen(233.0, 256.0),
                            Align2::CENTER_CENTER,
                            "STEPS · 384 kcal",
                            FontId::monospace(s(15.0)),
                            Color32::from_rgb(163, 230, 53),
                        );
                    }
                    1 => {
                        let pulse = (Local::now().timestamp_millis() as f32 / 140.0).sin() * s(5.0);
                        p.circle_filled(
                            to_screen(233.0, 165.0),
                            s(46.0) + pulse,
                            Color32::from_rgba_unmultiplied(239, 68, 68, 42),
                        );
                        p.text(
                            to_screen(233.0, 165.0),
                            Align2::CENTER_CENTER,
                            "♥",
                            FontId::proportional(s(64.0)),
                            Color32::from_rgb(239, 68, 68),
                        );
                        p.text(
                            to_screen(233.0, 260.0),
                            Align2::CENTER_CENTER,
                            format!("{} BPM", self.heart_bpm),
                            FontId::proportional(s(42.0)),
                            Color32::WHITE,
                        );
                        p.text(
                            to_screen(233.0, 304.0),
                            Align2::CENTER_CENTER,
                            "Resting 62 · Tap to measure",
                            FontId::proportional(s(16.0)),
                            Color32::from_rgb(148, 163, 184),
                        );
                    }
                    2 => {
                        p.text(
                            to_screen(233.0, 118.0),
                            Align2::CENTER_CENTER,
                            "WEATHER",
                            FontId::monospace(s(16.0)),
                            Color32::from_rgb(96, 165, 250),
                        );
                        p.text(
                            to_screen(233.0, 210.0),
                            Align2::CENTER_CENTER,
                            "22°C",
                            FontId::proportional(s(76.0)),
                            Color32::WHITE,
                        );
                        p.text(
                            to_screen(233.0, 282.0),
                            Align2::CENTER_CENTER,
                            "Clear Sky · H:25° L:15°",
                            FontId::proportional(s(19.0)),
                            Color32::from_rgb(203, 213, 225),
                        );
                    }
                    3 => {
                        p.text(
                            to_screen(233.0, 118.0),
                            Align2::CENTER_CENTER,
                            "SLEEP",
                            FontId::monospace(s(16.0)),
                            Color32::from_rgb(129, 140, 248),
                        );
                        p.text(
                            to_screen(233.0, 206.0),
                            Align2::CENTER_CENTER,
                            "7h 42m",
                            FontId::proportional(s(54.0)),
                            Color32::WHITE,
                        );
                        p.text(
                            to_screen(233.0, 270.0),
                            Align2::CENTER_CENTER,
                            "Deep 1h54m · REM 1h38m",
                            FontId::proportional(s(17.0)),
                            Color32::from_rgb(165, 180, 252),
                        );
                    }
                    _ => {
                        let (title, artist) = MUSIC_TRACKS[self.music_track_idx];
                        p.text(
                            to_screen(233.0, 134.0),
                            Align2::CENTER_CENTER,
                            "NOW PLAYING",
                            FontId::monospace(s(14.0)),
                            Color32::from_rgb(251, 113, 133),
                        );
                        p.text(
                            to_screen(233.0, 190.0),
                            Align2::CENTER_CENTER,
                            title,
                            FontId::proportional(s(28.0)),
                            Color32::WHITE,
                        );
                        p.text(
                            to_screen(233.0, 226.0),
                            Align2::CENTER_CENTER,
                            artist,
                            FontId::proportional(s(18.0)),
                            Color32::from_rgb(148, 163, 184),
                        );
                        draw_music_controls(p, &to_screen, s, self.music_playing, 300.0);
                    }
                }
                // Page dots
                for i in 0..NUM_QUICK_CARDS {
                    let dx = 233.0 + (i as f32 - 2.0) * 20.0;
                    p.circle_filled(
                        to_screen(dx, 412.0),
                        s(if i == idx { 5.5 } else { 4.0 }),
                        if i == idx {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(71, 85, 105)
                        },
                    );
                }
            }
            WatchScreen::AppLauncher => {
                p.circle_filled(center, screen_r, Color32::BLACK);
                let start_y = 92.0 - self.scroll_offset;
                for (i, app) in WatchApp::ALL.iter().enumerate() {
                    let y = start_y + i as f32 * 64.0;
                    if y < -30.0 || y > 496.0 {
                        continue;
                    }
                    // Subtle arc indentation matching circular AMOLED curvature
                    let norm_y = ((y - 233.0) / 233.0).clamp(-1.0, 1.0);
                    let inset = norm_y * norm_y * 42.0;
                    let icon_c = to_screen(102.0 + inset, y);
                    p.circle_filled(icon_c, s(23.0), app.color());
                    p.text(
                        icon_c,
                        Align2::CENTER_CENTER,
                        app.icon(),
                        FontId::monospace(s(11.5)),
                        Color32::BLACK,
                    );
                    p.text(
                        to_screen(142.0 + inset, y),
                        Align2::LEFT_CENTER,
                        app.name(),
                        FontId::proportional(s(24.0)),
                        Color32::WHITE,
                    );
                }
                // Curved scrollbar arc along right bezel
                let max_scroll = (WatchApp::ALL.len() as f32 * 64.0 - 280.0).max(1.0);
                let frac = (self.scroll_offset / max_scroll).clamp(0.0, 1.0);
                let arc_r = screen_r - 6.0;
                let base_a = -0.55 + frac * 0.85;
                let pts: Vec<Pos2> = (0..10)
                    .map(|k| {
                        let a = base_a + k as f32 * 0.03;
                        Pos2::new(center.x + a.cos() * arc_r, center.y + a.sin() * arc_r)
                    })
                    .collect();
                p.add(egui::Shape::line(
                    pts,
                    Stroke::new(3.0_f32, Color32::from_rgb(148, 163, 184)),
                ));
            }
            WatchScreen::PowerMenu => {
                p.circle_filled(center, screen_r, Color32::from_rgb(10, 12, 16));
                p.text(
                    to_screen(233.0, 88.0),
                    Align2::CENTER_CENTER,
                    "POWER",
                    FontId::proportional(s(22.0)),
                    Color32::from_rgb(148, 163, 184),
                );
                let buttons: [(&str, f32, Color32); 3] = [
                    ("Reboot Watch", 169.0, Color32::from_rgb(239, 68, 68)),
                    ("Sleep (AOD)", 249.0, Color32::from_rgb(56, 189, 248)),
                    ("Cancel", 329.0, Color32::from_rgb(51, 65, 85)),
                ];
                for (label, y, col) in buttons {
                    let r = Rect::from_center_size(to_screen(233.0, y), Vec2::new(s(240.0), s(56.0)));
                    p.rect_filled(r, CornerRadius::same(18), col);
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(s(22.0)),
                        Color32::WHITE,
                    );
                }
            }
            WatchScreen::App(app) => self.draw_app(p, center, screen_r, &to_screen, s, app),
        }

        // Tap ripple feedback
        if let Some((wp, t)) = self.tap_ripple {
            let progress = (t.elapsed().as_secs_f32() / 0.30).clamp(0.0, 1.0);
            let alpha = ((1.0 - progress) * 110.0) as u8;
            p.circle_filled(
                to_screen(wp.x, wp.y),
                s(10.0 + progress * 34.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
            );
        }

        // Toast pill
        if let Some((msg, t)) = &self.toast {
            let rem = 1.6 - t.elapsed().as_secs_f32();
            if rem > 0.0 {
                let a = (rem.min(0.4) / 0.4 * 230.0) as u8;
                let pill = Rect::from_center_size(to_screen(233.0, 404.0), Vec2::new(s(210.0), s(38.0)));
                p.rect_filled(
                    pill,
                    CornerRadius::same(16),
                    Color32::from_rgba_unmultiplied(30, 41, 59, a),
                );
                p.text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(s(16.0)),
                    Color32::from_rgba_unmultiplied(255, 255, 255, a),
                );
            }
        }

        // Brightness dimming overlay (skip for Flashlight)
        if self.screen != WatchScreen::App(WatchApp::Flashlight) && self.brightness < 0.99 {
            let dim = ((1.0 - self.brightness.clamp(0.25, 1.0)) * 220.0) as u8;
            p.circle_filled(center, screen_r, Color32::from_rgba_unmultiplied(0, 0, 0, dim));
        }
    }

    fn draw_app(
        &self,
        p: &Painter,
        center: Pos2,
        screen_r: f32,
        to_screen: &impl Fn(f32, f32) -> Pos2,
        s: impl Fn(f32) -> f32,
        app: WatchApp,
    ) {
        if app == WatchApp::Flashlight {
            p.circle_filled(center, screen_r, Color32::from_rgb(252, 252, 250));
            p.text(
                to_screen(233.0, 396.0),
                Align2::CENTER_CENTER,
                "Tap to turn off",
                FontId::proportional(s(17.0)),
                Color32::from_rgb(100, 116, 139),
            );
            return;
        }

        p.circle_filled(center, screen_r, Color32::from_rgb(6, 9, 14));
        p.text(
            to_screen(233.0, 52.0),
            Align2::CENTER_CENTER,
            app.name().to_uppercase(),
            FontId::monospace(s(16.0)),
            app.color(),
        );

        match app {
            WatchApp::Workouts => {
                if self.workout_active {
                    let secs = self.workout_elapsed_secs as u64;
                    let mm = (secs / 60) % 60;
                    let ss = secs % 60;
                    let hh = secs / 3600;
                    let sim_hr = 128 + ((self.workout_elapsed_secs * 0.7).sin() * 14.0) as i32;
                    let kcal = (self.workout_elapsed_secs * 0.19) as u32;
                    p.text(
                        to_screen(233.0, 112.0),
                        Align2::CENTER_CENTER,
                        WORKOUT_SPORTS[self.workout_sport_idx],
                        FontId::proportional(s(26.0)),
                        Color32::WHITE,
                    );
                    p.text(
                        to_screen(233.0, 186.0),
                        Align2::CENTER_CENTER,
                        format!("{hh:02}:{mm:02}:{ss:02}"),
                        FontId::monospace(s(44.0)),
                        Color32::from_rgb(163, 230, 53),
                    );
                    p.text(
                        to_screen(233.0, 248.0),
                        Align2::CENTER_CENTER,
                        format!("♥ {sim_hr} bpm   ·   {kcal} kcal"),
                        FontId::proportional(s(20.0)),
                        Color32::from_rgb(203, 213, 225),
                    );
                    let pause_btn =
                        Rect::from_center_size(to_screen(156.0, 330.0), Vec2::new(s(132.0), s(52.0)));
                    p.rect_filled(
                        pause_btn,
                        CornerRadius::same(16),
                        Color32::from_rgb(250, 204, 21),
                    );
                    p.text(
                        pause_btn.center(),
                        Align2::CENTER_CENTER,
                        if self.workout_paused { "Resume" } else { "Pause" },
                        FontId::proportional(s(19.0)),
                        Color32::BLACK,
                    );
                    let end_btn =
                        Rect::from_center_size(to_screen(310.0, 330.0), Vec2::new(s(132.0), s(52.0)));
                    p.rect_filled(
                        end_btn,
                        CornerRadius::same(16),
                        Color32::from_rgb(239, 68, 68),
                    );
                    p.text(
                        end_btn.center(),
                        Align2::CENTER_CENTER,
                        "End",
                        FontId::proportional(s(19.0)),
                        Color32::WHITE,
                    );
                } else {
                    let start_y = 112.0 - self.scroll_offset;
                    for (i, sport) in WORKOUT_SPORTS.iter().enumerate() {
                        let y = start_y + i as f32 * 58.0;
                        if y < 60.0 || y > 410.0 {
                            continue;
                        }
                        let row =
                            Rect::from_center_size(to_screen(233.0, y), Vec2::new(s(300.0), s(46.0)));
                        p.rect_filled(row, CornerRadius::same(14), Color32::from_rgb(22, 30, 42));
                        p.text(
                            row.center(),
                            Align2::CENTER_CENTER,
                            *sport,
                            FontId::proportional(s(22.0)),
                            Color32::WHITE,
                        );
                    }
                }
            }
            WatchApp::Activity => {
                draw_activity_rings(p, center, s(126.0), s(18.0), 0.80, 0.64, 0.72);
                p.text(
                    to_screen(233.0, 212.0),
                    Align2::CENTER_CENTER,
                    "6,420",
                    FontId::proportional(s(38.0)),
                    Color32::WHITE,
                );
                p.text(
                    to_screen(233.0, 248.0),
                    Align2::CENTER_CENTER,
                    "384 kcal · 36m",
                    FontId::proportional(s(18.0)),
                    Color32::from_rgb(203, 213, 225),
                );
            }
            WatchApp::HeartRate => {
                let pulse = if self.hr_measuring {
                    (Local::now().timestamp_millis() as f32 / 110.0).sin() * s(8.0)
                } else {
                    (Local::now().timestamp_millis() as f32 / 220.0).sin() * s(3.0)
                };
                p.circle_filled(
                    to_screen(233.0, 152.0),
                    s(48.0) + pulse,
                    Color32::from_rgba_unmultiplied(239, 68, 68, 45),
                );
                p.text(
                    to_screen(233.0, 152.0),
                    Align2::CENTER_CENTER,
                    "♥",
                    FontId::proportional(s(66.0)),
                    Color32::from_rgb(239, 68, 68),
                );
                p.text(
                    to_screen(233.0, 244.0),
                    Align2::CENTER_CENTER,
                    format!("{} BPM", self.heart_bpm),
                    FontId::proportional(s(46.0)),
                    Color32::WHITE,
                );
                let btn =
                    Rect::from_center_size(to_screen(233.0, 342.0), Vec2::new(s(190.0), s(52.0)));
                p.rect_filled(btn, CornerRadius::same(18), Color32::from_rgb(239, 68, 68));
                p.text(
                    btn.center(),
                    Align2::CENTER_CENTER,
                    if self.hr_measuring {
                        "Measuring…"
                    } else {
                        "Measure"
                    },
                    FontId::proportional(s(21.0)),
                    Color32::WHITE,
                );
            }
            WatchApp::SpO2 => {
                p.text(
                    to_screen(233.0, 204.0),
                    Align2::CENTER_CENTER,
                    "98%",
                    FontId::proportional(s(76.0)),
                    Color32::from_rgb(56, 189, 248),
                );
                p.text(
                    to_screen(233.0, 280.0),
                    Align2::CENTER_CENTER,
                    "Normal blood oxygen",
                    FontId::proportional(s(20.0)),
                    Color32::from_rgb(203, 213, 225),
                );
            }
            WatchApp::Stress => {
                p.text(
                    to_screen(233.0, 204.0),
                    Align2::CENTER_CENTER,
                    "28",
                    FontId::proportional(s(76.0)),
                    Color32::from_rgb(45, 212, 191),
                );
                p.text(
                    to_screen(233.0, 280.0),
                    Align2::CENTER_CENTER,
                    "Relaxed · Low stress",
                    FontId::proportional(s(20.0)),
                    Color32::from_rgb(203, 213, 225),
                );
            }
            WatchApp::Sleep => {
                p.text(
                    to_screen(233.0, 196.0),
                    Align2::CENTER_CENTER,
                    "7h 42m",
                    FontId::proportional(s(56.0)),
                    Color32::from_rgb(129, 140, 248),
                );
                p.text(
                    to_screen(233.0, 268.0),
                    Align2::CENTER_CENTER,
                    "Deep 1h54m · Light 4h10m",
                    FontId::proportional(s(18.0)),
                    Color32::from_rgb(203, 213, 225),
                );
                p.text(
                    to_screen(233.0, 300.0),
                    Align2::CENTER_CENTER,
                    "REM 1h38m · Score 86",
                    FontId::proportional(s(18.0)),
                    Color32::from_rgb(148, 163, 184),
                );
            }
            WatchApp::Weather => {
                p.text(
                    to_screen(233.0, 186.0),
                    Align2::CENTER_CENTER,
                    "22°C",
                    FontId::proportional(s(76.0)),
                    Color32::WHITE,
                );
                p.text(
                    to_screen(233.0, 256.0),
                    Align2::CENTER_CENTER,
                    "Clear Sky",
                    FontId::proportional(s(26.0)),
                    Color32::from_rgb(96, 165, 250),
                );
                p.text(
                    to_screen(233.0, 302.0),
                    Align2::CENTER_CENTER,
                    "Humidity 48% · Wind 9 km/h",
                    FontId::proportional(s(17.0)),
                    Color32::from_rgb(148, 163, 184),
                );
            }
            WatchApp::Phone => {
                p.text(
                    to_screen(233.0, 178.0),
                    Align2::CENTER_CENTER,
                    "BT CALLING",
                    FontId::proportional(s(28.0)),
                    Color32::from_rgb(52, 211, 153),
                );
                p.text(
                    to_screen(233.0, 232.0),
                    Align2::CENTER_CENTER,
                    "Connected to Phone",
                    FontId::proportional(s(20.0)),
                    Color32::WHITE,
                );
                p.text(
                    to_screen(233.0, 286.0),
                    Align2::CENTER_CENTER,
                    "No recent calls",
                    FontId::proportional(s(18.0)),
                    Color32::from_rgb(148, 163, 184),
                );
            }
            WatchApp::Music => {
                let (title, artist) = MUSIC_TRACKS[self.music_track_idx];
                p.text(
                    to_screen(233.0, 164.0),
                    Align2::CENTER_CENTER,
                    title,
                    FontId::proportional(s(30.0)),
                    Color32::WHITE,
                );
                p.text(
                    to_screen(233.0, 208.0),
                    Align2::CENTER_CENTER,
                    artist,
                    FontId::proportional(s(20.0)),
                    Color32::from_rgb(148, 163, 184),
                );
                draw_music_controls(p, to_screen, &s, self.music_playing, 308.0);
            }
            WatchApp::Stopwatch => {
                let cur = self.current_stopwatch();
                let mins = cur.as_secs() / 60;
                let secs = cur.as_secs() % 60;
                let centis = (cur.subsec_millis() / 10) as u64;
                p.text(
                    to_screen(233.0, 156.0),
                    Align2::CENTER_CENTER,
                    format!("{mins:02}:{secs:02}.{centis:02}"),
                    FontId::monospace(s(48.0)),
                    Color32::WHITE,
                );
                for (i, lap) in self.sw_laps.iter().enumerate() {
                    let lm = lap.as_secs() / 60;
                    let ls = lap.as_secs() % 60;
                    let lc = lap.subsec_millis() / 10;
                    p.text(
                        to_screen(233.0, 208.0 + i as f32 * 24.0),
                        Align2::CENTER_CENTER,
                        format!("Lap {}: {lm:02}:{ls:02}.{lc:02}", self.sw_laps.len() - i),
                        FontId::monospace(s(15.0)),
                        Color32::from_rgb(148, 163, 184),
                    );
                }
                let start_btn =
                    Rect::from_center_size(to_screen(156.0, 326.0), Vec2::new(s(132.0), s(52.0)));
                p.rect_filled(
                    start_btn,
                    CornerRadius::same(16),
                    if self.sw_running {
                        Color32::from_rgb(250, 204, 21)
                    } else {
                        Color32::from_rgb(52, 211, 153)
                    },
                );
                p.text(
                    start_btn.center(),
                    Align2::CENTER_CENTER,
                    if self.sw_running { "Pause" } else { "Start" },
                    FontId::proportional(s(19.0)),
                    Color32::BLACK,
                );
                let lap_btn =
                    Rect::from_center_size(to_screen(310.0, 326.0), Vec2::new(s(132.0), s(52.0)));
                p.rect_filled(lap_btn, CornerRadius::same(16), Color32::from_rgb(51, 65, 85));
                p.text(
                    lap_btn.center(),
                    Align2::CENTER_CENTER,
                    if self.sw_running { "Lap" } else { "Reset" },
                    FontId::proportional(s(19.0)),
                    Color32::WHITE,
                );
            }
            WatchApp::Timer => {
                let total_s = self.timer_remaining.as_secs();
                let mm = total_s / 60;
                let ss = total_s % 60;
                p.text(
                    to_screen(233.0, 174.0),
                    Align2::CENTER_CENTER,
                    format!("{mm:02}:{ss:02}"),
                    FontId::monospace(s(64.0)),
                    Color32::from_rgb(251, 146, 60),
                );
                let run_btn =
                    Rect::from_center_size(to_screen(156.0, 302.0), Vec2::new(s(132.0), s(48.0)));
                p.rect_filled(run_btn, CornerRadius::same(16), Color32::from_rgb(251, 146, 60));
                p.text(
                    run_btn.center(),
                    Align2::CENTER_CENTER,
                    if self.timer_running { "Pause" } else { "Start" },
                    FontId::proportional(s(19.0)),
                    Color32::BLACK,
                );
                let rst_btn =
                    Rect::from_center_size(to_screen(310.0, 302.0), Vec2::new(s(132.0), s(48.0)));
                p.rect_filled(rst_btn, CornerRadius::same(16), Color32::from_rgb(51, 65, 85));
                p.text(
                    rst_btn.center(),
                    Align2::CENTER_CENTER,
                    "Reset",
                    FontId::proportional(s(19.0)),
                    Color32::WHITE,
                );
                for (i, label) in ["1m", "3m", "5m", "10m"].iter().enumerate() {
                    let x = 113.0 + i as f32 * 80.0;
                    let r = Rect::from_center_size(to_screen(x, 372.0), Vec2::new(s(68.0), s(40.0)));
                    p.rect_filled(r, CornerRadius::same(12), Color32::from_rgb(30, 41, 59));
                    p.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        *label,
                        FontId::proportional(s(16.0)),
                        Color32::WHITE,
                    );
                }
            }
            WatchApp::Alarm => {
                for (i, (h, m, on)) in self.alarms.iter().enumerate() {
                    let y = 152.0 + i as f32 * 76.0;
                    let r = Rect::from_center_size(to_screen(233.0, y), Vec2::new(s(300.0), s(58.0)));
                    p.rect_filled(r, CornerRadius::same(14), Color32::from_rgb(20, 26, 36));
                    p.text(
                        to_screen(108.0, y),
                        Align2::LEFT_CENTER,
                        format!("{h:02}:{m:02}"),
                        FontId::monospace(s(28.0)),
                        if *on {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(100, 116, 139)
                        },
                    );
                    p.circle_filled(
                        to_screen(344.0, y),
                        s(14.0),
                        if *on {
                            Color32::from_rgb(52, 211, 153)
                        } else {
                            Color32::from_rgb(51, 65, 85)
                        },
                    );
                }
            }
            WatchApp::Settings => {
                let rows: [(&str, String); 5] = [
                    ("Watch Face", String::from("›")),
                    ("AOD Dim", if self.aod_dimmed { "ON".into() } else { "OFF".into() }),
                    ("Brightness", format!("{:.0}%", self.brightness * 100.0)),
                    ("About", String::from("V1.0.6")),
                    ("Reboot Watch", String::from("↺")),
                ];
                for (i, (label, val)) in rows.iter().enumerate() {
                    let y = 131.0 + i as f32 * 62.0 - self.scroll_offset;
                    if y < 62.0 || y > 430.0 {
                        continue;
                    }
                    let row =
                        Rect::from_center_size(to_screen(233.0, y), Vec2::new(s(308.0), s(50.0)));
                    p.rect_filled(
                        row,
                        CornerRadius::same(14),
                        if i == 4 {
                            Color32::from_rgb(68, 28, 32)
                        } else {
                            Color32::from_rgb(20, 26, 36)
                        },
                    );
                    p.text(
                        to_screen(98.0, y),
                        Align2::LEFT_CENTER,
                        *label,
                        FontId::proportional(s(20.0)),
                        Color32::WHITE,
                    );
                    p.text(
                        to_screen(366.0, y),
                        Align2::RIGHT_CENTER,
                        val,
                        FontId::monospace(s(17.0)),
                        Color32::from_rgb(148, 163, 184),
                    );
                }
            }
            WatchApp::Flashlight => unreachable!(),
        }
    }
}

fn draw_activity_rings(
    p: &Painter,
    center: Pos2,
    outer_r: f32,
    stroke_w: f32,
    r1: f32,
    r2: f32,
    r3: f32,
) {
    let specs = [
        (outer_r, r1, Color32::from_rgb(244, 63, 94)),
        (outer_r - stroke_w - 4.0, r2, Color32::from_rgb(163, 230, 53)),
        (
            outer_r - (stroke_w + 4.0) * 2.0,
            r3,
            Color32::from_rgb(56, 189, 248),
        ),
    ];
    let start = -std::f32::consts::FRAC_PI_2;
    for (radius, frac, col) in specs {
        let track = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 45);
        p.circle_stroke(center, radius, Stroke::new(stroke_w, track));
        let steps = (frac * 56.0).max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let a = start + (i as f32 / steps as f32) * frac * std::f32::consts::TAU;
                Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(stroke_w, col)));
    }
}

fn draw_music_controls(
    p: &Painter,
    to_screen: &impl Fn(f32, f32) -> Pos2,
    s: impl Fn(f32) -> f32,
    playing: bool,
    y: f32,
) {
    p.circle_filled(to_screen(135.0, y), s(28.0), Color32::from_rgb(30, 41, 59));
    p.text(
        to_screen(135.0, y),
        Align2::CENTER_CENTER,
        "◀◀",
        FontId::proportional(s(17.0)),
        Color32::WHITE,
    );
    p.circle_filled(to_screen(233.0, y), s(38.0), Color32::from_rgb(251, 113, 133));
    p.text(
        to_screen(233.0, y),
        Align2::CENTER_CENTER,
        if playing { "❚❚" } else { "▶" },
        FontId::proportional(s(24.0)),
        Color32::BLACK,
    );
    p.circle_filled(to_screen(331.0, y), s(28.0), Color32::from_rgb(30, 41, 59));
    p.text(
        to_screen(331.0, y),
        Align2::CENTER_CENTER,
        "▶▶",
        FontId::proportional(s(17.0)),
        Color32::WHITE,
    );
}

pub fn draw_crown_knurling(p: &Painter, crown_rect: Rect, angle: f32) {
    let ridges = 7;
    let shift = (angle * 3.0).rem_euclid(1.0);
    for i in 0..ridges {
        let t = ((i as f32 + shift) / ridges as f32).clamp(0.08, 0.92);
        let y = crown_rect.top() + t * crown_rect.height();
        p.line_segment(
            [
                Pos2::new(crown_rect.left() + 3.0, y),
                Pos2::new(crown_rect.right() - 3.0, y),
            ],
            Stroke::new(1.2_f32, Color32::from_rgb(176, 188, 204)),
        );
    }
    let _ = StrokeKind::Middle;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn interactive_navigation_crown_button_and_swipes() {
        let ota = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"));
        let mut mgr = WatchFaceManager::discover(ota, None);
        let mut os = WatchOsState::new();

        assert_eq!(os.screen, WatchScreen::WatchFace);

        // Crown click: WatchFace -> AppLauncher -> WatchFace
        os.handle_crown_click();
        assert_eq!(os.screen, WatchScreen::AppLauncher);

        // Crown scroll inside AppLauncher advances scroll_offset
        os.handle_crown_scroll(-40.0, &mut mgr);
        assert!(os.scroll_offset > 0.0);

        os.handle_crown_click();
        assert_eq!(os.screen, WatchScreen::WatchFace);

        // Second button: WatchFace -> Workouts
        os.handle_second_button_click();
        assert_eq!(os.screen, WatchScreen::App(WatchApp::Workouts));

        // Return home, test swipes
        os.handle_crown_click();
        assert_eq!(os.screen, WatchScreen::WatchFace);

        os.handle_touch_event(TouchEvent::SwipeDown, &mut mgr);
        assert_eq!(os.screen, WatchScreen::QuickSettings);
        os.handle_touch_event(TouchEvent::SwipeUp, &mut mgr);
        assert_eq!(os.screen, WatchScreen::WatchFace);

        os.handle_touch_event(TouchEvent::SwipeUp, &mut mgr);
        assert_eq!(os.screen, WatchScreen::Notifications);
        os.handle_touch_event(TouchEvent::SwipeDown, &mut mgr);
        assert_eq!(os.screen, WatchScreen::WatchFace);

        os.handle_touch_event(TouchEvent::SwipeLeft, &mut mgr);
        assert_eq!(os.screen, WatchScreen::QuickCard(0));
        os.handle_touch_event(TouchEvent::SwipeLeft, &mut mgr);
        assert_eq!(os.screen, WatchScreen::QuickCard(1));
    }
}
