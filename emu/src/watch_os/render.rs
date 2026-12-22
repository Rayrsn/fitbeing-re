use super::{WatchApp, WatchOsState, WatchScreen, MUSIC_TRACKS, NUM_QUICK_CARDS};
use crate::watchface::{WatchFaceManager, FACE_SIZE};
use chrono::Local;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind,
    TextureHandle, Vec2,
};

impl WatchOsState {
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

}

pub(super) fn draw_activity_rings(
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

pub(super) fn draw_music_controls(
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

