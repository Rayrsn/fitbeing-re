mod apps;
mod input;
mod render;

pub use render::draw_crown_knurling;

use eframe::egui::{Color32, Pos2};
use std::time::{Duration, Instant};

pub(super) const NUM_QUICK_CARDS: usize = 5;
pub(super) const SWIPE_THRESHOLD: f32 = 24.0;
pub(super) const LONG_PRESS_DURATION: Duration = Duration::from_millis(600);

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

pub(super) const WORKOUT_SPORTS: &[&str] = &[
    "Outdoor Run",
    "Walking",
    "Cycling",
    "HIIT",
    "Swimming",
    "Yoga",
];

pub(super) const MUSIC_TRACKS: &[(&str, &str)] = &[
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

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watchface::WatchFaceManager;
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
