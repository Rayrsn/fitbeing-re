use super::render::{draw_activity_rings, draw_music_controls};
use super::{WatchApp, WatchOsState, MUSIC_TRACKS, WORKOUT_SPORTS};
use chrono::Local;
use eframe::egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Vec2};

impl WatchOsState {
    pub(super) fn draw_app(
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
