use super::worker::EmuCmd;
use super::KronoEmuApp;
use crate::cpu::BootStage;
use crate::flash::Slot;
use crate::watch_os::{draw_crown_knurling, WatchOsState};
use crate::watchface::FACE_SIZE;
use chrono::{Local, Timelike};
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureOptions, Vec2,
};
use std::time::{Duration, Instant};

impl KronoEmuApp {
    pub(super) fn refresh_face_texture(&mut self, ctx: &egui::Context) {
        let now = Local::now();
        let key = (
            self.face_mgr.selected_idx,
            self.aod_dimmed,
            now.hour(),
            now.minute(),
        );
        if key != self.last_face_key || self.face_texture.is_none() {
            let rgba = self
                .face_mgr
                .render_frame_rgba(self.aod_dimmed, self.battery_pct);
            let img = ColorImage::from_rgba_unmultiplied([FACE_SIZE, FACE_SIZE], &rgba);
            self.face_texture = Some(ctx.load_texture("watch_face", img, TextureOptions::LINEAR));
            self.last_face_key = key;
        }
    }

    pub(super) fn draw_boot_splash(&self, p: &egui::Painter, center: Pos2, screen_r: f32) {
        let (stage_label, target_prog) = match self.worker.snap.boot_stage {
            BootStage::Bootloader => ("Verifying OTA 0xdeebeefa…", 0.18_f32),
            BootStage::ZephyrInit => ("Booting Zephyr OS…", 0.52_f32),
            BootStage::KernelReady => ("Initializing Display & GPU…", 0.84_f32),
            BootStage::DisplayReady => ("Starting Watch Face…", 1.0_f32),
            BootStage::Faulted => ("Boot Halted", 0.0_f32),
        };
        let step_prog = (self.worker.snap.total_steps as f32 / 3_500_000.0).clamp(0.0, 1.0);
        let prog = target_prog.max(step_prog * 0.92).clamp(0.08, 1.0);

        // Subtle track ring
        p.circle_stroke(
            center,
            screen_r - 12.0,
            Stroke::new(3.0_f32, Color32::from_rgb(24, 30, 38)),
        );

        // Smooth emerald arc representing real boot progress
        let arc_steps = (prog * 64.0).max(2.0) as usize;
        let start_angle = -std::f32::consts::FRAC_PI_2;
        let span = prog * std::f32::consts::TAU;
        let pts: Vec<Pos2> = (0..=arc_steps)
            .map(|i| {
                let t = i as f32 / arc_steps as f32;
                let a = start_angle + t * span;
                Pos2::new(
                    center.x + a.cos() * (screen_r - 12.0),
                    center.y + a.sin() * (screen_r - 12.0),
                )
            })
            .collect();
        if pts.len() >= 2 {
            p.add(egui::Shape::line(
                pts,
                Stroke::new(3.5_f32, Color32::from_rgb(52, 211, 153)),
            ));
        }

        // Authentic Zeblaze / Kriki OS first-boot wordmark
        p.text(
            Pos2::new(center.x, center.y - 26.0),
            Align2::CENTER_CENTER,
            "ZEBLAZE",
            FontId::proportional(28.0),
            Color32::from_rgb(241, 245, 249),
        );
        p.text(
            Pos2::new(center.x, center.y + 8.0),
            Align2::CENTER_CENTER,
            "KRIKI OS · V1.0.6",
            FontId::monospace(11.5),
            Color32::from_rgb(217, 255, 116),
        );
        p.text(
            Pos2::new(center.x, center.y + 52.0),
            Align2::CENTER_CENTER,
            stage_label,
            FontId::monospace(11.0),
            Color32::from_rgb(148, 163, 184),
        );
        p.text(
            Pos2::new(center.x, center.y + 74.0),
            Align2::CENTER_CENTER,
            format!(
                "{} steps · 0x{:08x}",
                self.worker.snap.total_steps, self.worker.snap.pc as u32
            ),
            FontId::monospace(9.5),
            Color32::from_rgb(100, 116, 139),
        );
    }


    pub(super) fn draw_watch_bezel(&mut self, ui: &mut egui::Ui) {
        let desired = Vec2::new(396.0, 380.0);
        let (rect, _resp) = ui.allocate_exact_size(desired, Sense::hover());
        let p = ui.painter_at(rect);
        let center = rect.center();
        let screen_r = 158.0;

        let splash_elapsed = self.boot_started_at.elapsed() >= Duration::from_millis(850);
        let interactive_ready = self.worker.snap.boot_ok
            && self.worker.snap.boot_stage == BootStage::DisplayReady
            && splash_elapsed;

        // Capture scroll wheel when hovering over the watch bezel or crown
        let crown_pos = Pos2::new(center.x + 178.0, center.y - 44.0);
        let crown_rect = Rect::from_center_size(crown_pos, Vec2::new(18.0, 46.0));
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if interactive_ready && scroll_y.abs() > 0.1 {
            if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                if rect.expand(16.0).contains(pointer) || crown_rect.expand(16.0).contains(pointer) {
                    if self.prefer_real_fb {
                        let mag = (scroll_y.abs() * 0.6).clamp(8.0, 24.0) as i16;
                        let step: i16 = if scroll_y > 0.0 { -mag } else { mag };
                        self.watch_os.crown_angle += step as f32 * 0.06;
                        // Unmodified v1.0.6 indev_encoder_proc (0x1002_385e) zeroes enc_diff unless
                        // LV_INDEV_STATE_PRESSED (1) is set alongside non-zero enc_diff.
                        self.worker.send(EmuCmd::Crown {
                            diff: step,
                            pressed: true,
                        });
                    } else {
                        let act = self
                            .watch_os
                            .handle_crown_scroll(scroll_y, &mut self.face_mgr);
                        self.apply_watch_action(act);
                    }
                }
            }
        }

        // Outer metallic crown at ~2 o'clock (click: launcher/home, hold: power menu, drag: scroll)
        let crown_resp = ui.interact(
            crown_rect.expand(5.0),
            ui.id().with("watch_crown"),
            Sense::click_and_drag(),
        );
        if crown_resp.is_pointer_button_down_on() {
            if self.crown_press_start.is_none() {
                self.crown_press_start = Some(Instant::now());
                self.crown_long_fired = false;
            } else if !self.crown_long_fired
                && crown_resp.drag_delta().length() < 2.0
                && self
                    .crown_press_start
                    .map(|t| t.elapsed() >= Duration::from_millis(650))
                    .unwrap_or(false)
            {
                self.crown_long_fired = true;
                if interactive_ready {
                    if self.prefer_real_fb {
                        self.worker.send(EmuCmd::CrownButton);
                    } else {
                        let act = self.watch_os.handle_crown_long_press();
                        self.apply_watch_action(act);
                    }
                }
            }
        } else {
            self.crown_press_start = None;
            self.crown_long_fired = false;
        }
        if crown_resp.dragged() && interactive_ready {
            let dy = crown_resp.drag_delta().y;
            if dy.abs() > 0.1 {
                if self.prefer_real_fb {
                    let mag = (dy.abs() * 1.5).clamp(4.0, 24.0) as i16;
                    let step: i16 = if dy > 0.0 { mag } else { -mag };
                    self.watch_os.crown_angle += step as f32 * 0.06;
                    self.worker.send(EmuCmd::Crown {
                        diff: step,
                        pressed: true,
                    });
                } else {
                    let act = self
                        .watch_os
                        .handle_crown_scroll(-dy * 2.5, &mut self.face_mgr);
                    self.apply_watch_action(act);
                }
            }
        }
        if crown_resp.clicked() && !self.crown_long_fired {
            if interactive_ready {
                if self.prefer_real_fb {
                    self.worker.send(EmuCmd::CrownButton);
                } else {
                    let act = self.watch_os.handle_crown_click();
                    self.apply_watch_action(act);
                }
            } else {
                self.aod_dimmed = !self.aod_dimmed;
                self.watch_os.aod_dimmed = self.aod_dimmed;
            }
        }
        p.rect_filled(
            crown_rect,
            CornerRadius::same(5),
            if crown_resp.hovered() || crown_resp.dragged() {
                Color32::from_rgb(122, 132, 148)
            } else {
                Color32::from_rgb(95, 104, 118)
            },
        );
        draw_crown_knurling(&p, crown_rect, self.watch_os.crown_angle);
        p.rect_stroke(
            crown_rect,
            CornerRadius::same(5),
            Stroke::new(1.5_f32, Color32::from_rgb(160, 172, 188)),
            StrokeKind::Middle,
        );
        crown_resp.on_hover_text(
            "Crown: Click Launcher/Home · Hold Power Menu · Drag/Scroll to scroll",
        );

        // Second button at ~4 o'clock (click: Workouts / Pause-Resume, hold: HUD overlay)
        let btn_pos = Pos2::new(center.x + 174.0, center.y + 62.0);
        let btn_rect = Rect::from_center_size(btn_pos, Vec2::new(12.0, 34.0));
        let btn_resp = ui.interact(
            btn_rect.expand(5.0),
            ui.id().with("watch_side_btn"),
            Sense::click_and_drag(),
        );
        if btn_resp.is_pointer_button_down_on() {
            if self.btn_press_start.is_none() {
                self.btn_press_start = Some(Instant::now());
                self.btn_long_fired = false;
            } else if !self.btn_long_fired
                && self
                    .btn_press_start
                    .map(|t| t.elapsed() >= Duration::from_millis(650))
                    .unwrap_or(false)
            {
                self.btn_long_fired = true;
                if interactive_ready {
                    if self.prefer_real_fb {
                        self.worker.send(EmuCmd::SideButton);
                    } else {
                        let act = self.watch_os.handle_second_button_long_press();
                        self.apply_watch_action(act);
                    }
                }
            }
        } else {
            self.btn_press_start = None;
            self.btn_long_fired = false;
        }
        if btn_resp.clicked() && !self.btn_long_fired {
            if interactive_ready {
                if self.prefer_real_fb {
                    self.worker.send(EmuCmd::SideButton);
                } else {
                    let act = self.watch_os.handle_second_button_click();
                    self.apply_watch_action(act);
                }
            } else {
                self.show_hud_overlay = !self.show_hud_overlay;
                self.watch_os.hud_active = self.show_hud_overlay;
            }
        }
        p.rect_filled(
            btn_rect,
            CornerRadius::same(4),
            if btn_resp.hovered() {
                Color32::from_rgb(190, 62, 62)
            } else {
                Color32::from_rgb(150, 48, 48)
            },
        );
        btn_resp.on_hover_text("Second Button: Click Workouts (or Pause/Resume) · Hold HUD Overlay");

        // Metallic watch bezel rings
        p.circle_filled(center, 180.0, Color32::from_rgb(38, 43, 52));
        p.circle_stroke(center, 180.0, Stroke::new(2.0_f32, Color32::from_rgb(112, 122, 138)));
        p.circle_filled(center, 168.0, Color32::from_rgb(18, 21, 27));
        p.circle_stroke(center, 168.0, Stroke::new(1.5_f32, Color32::from_rgb(64, 72, 86)));

        // AMOLED circular screen (466x466 virtual display scaled down)
        p.circle_filled(center, screen_r, Color32::BLACK);

        // Touchscreen interaction layer (Tap, Long-Press, Swipe Up/Down/Left/Right)
        let screen_rect = Rect::from_center_size(center, Vec2::splat(screen_r * 2.0));
        if let Some(h) = self.harness.as_mut() {
            h.last_screen_rect = Some(screen_rect);
        }
        let touch_resp = ui.interact(
            screen_rect,
            ui.id().with("watch_touch_screen"),
            Sense::click_and_drag(),
        );
        if interactive_ready {
            let scale_inv = FACE_SIZE as f32 / (screen_r * 2.0);
            let to_watch = |sp: Pos2| -> Pos2 {
                Pos2::new(
                    (sp.x - center.x) * scale_inv + FACE_SIZE as f32 * 0.5,
                    (sp.y - center.y) * scale_inv + FACE_SIZE as f32 * 0.5,
                )
            };
            if touch_resp.is_pointer_button_down_on() {
                if let Some(pos) = touch_resp.interact_pointer_pos() {
                    let wp = to_watch(pos);
                    if self.prefer_real_fb {
                        let tx = wp.x.clamp(0.0, 465.0) as u16;
                        let ty = wp.y.clamp(0.0, 465.0) as u16;
                        if self.screen_press_start.is_none() {
                            self.worker.send(EmuCmd::Touch {
                                x: tx,
                                y: ty,
                                pressed: false,
                            });
                            self.worker.send(EmuCmd::Touch {
                                x: tx,
                                y: ty,
                                pressed: true,
                            });
                            self.last_touch_xy = Some((tx, ty));
                        } else if self.last_touch_xy != Some((tx, ty)) {
                            self.worker.send(EmuCmd::Touch {
                                x: tx,
                                y: ty,
                                pressed: true,
                            });
                            self.last_touch_xy = Some((tx, ty));
                        }
                    }
                    if self.screen_press_start.is_none() {
                        self.screen_press_start = Some((pos, Instant::now()));
                        self.screen_long_fired = false;
                    } else if let Some((start_pos, t0)) = self.screen_press_start {
                        if !self.prefer_real_fb
                            && !self.screen_long_fired
                            && (pos - start_pos).length() < 16.0
                            && t0.elapsed() >= Duration::from_millis(600)
                        {
                            self.screen_long_fired = true;
                            let ev = crate::watch_os::TouchEvent::LongPress(wp);
                            let act = self.watch_os.handle_touch_event(ev, &mut self.face_mgr);
                            self.apply_watch_action(act);
                        }
                    }
                }
            } else if let Some((start_pos, t0)) = self.screen_press_start.take() {
                let end_pos = ui
                    .input(|i| i.pointer.interact_pos())
                    .unwrap_or(start_pos);
                let w_end = to_watch(end_pos);
                if self.prefer_real_fb {
                    self.worker.send(EmuCmd::Touch {
                        x: w_end.x.clamp(0.0, 465.0) as u16,
                        y: w_end.y.clamp(0.0, 465.0) as u16,
                        pressed: false,
                    });
                    self.last_touch_xy = None;
                } else if !self.screen_long_fired {
                    let w_start = to_watch(start_pos);
                    let ev = WatchOsState::classify_gesture(w_start, w_end, t0.elapsed());
                    let act = self.watch_os.handle_touch_event(ev, &mut self.face_mgr);
                    self.apply_watch_action(act);
                }
                self.screen_long_fired = false;
            }
        }

        let show_face = self.worker.snap.boot_ok
            && self.worker.snap.boot_stage == BootStage::DisplayReady
            && splash_elapsed;

        if self.prefer_real_fb {
            if let Some(tex) = &self.fb_texture {
                // Priority 1: Real firmware PSRAM framebuffer
                p.image(
                    tex.id(),
                    screen_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else if show_face {
                // Priority 3: Interactive Kriki OS watch UI & default watch face (Dynamic 1)
                let fade = self
                    .display_ready_at
                    .map(|t| (t.elapsed().as_secs_f32() / 0.35).clamp(0.0, 1.0))
                    .unwrap_or(1.0);
                self.watch_os.draw_screen(
                    &p,
                    center,
                    screen_r,
                    &self.face_mgr,
                    &self.face_texture,
                    fade,
                    self.battery_pct,
                );
            } else if self.worker.snap.boot_ok && self.worker.snap.boot_stage != BootStage::Faulted {
                // Priority 2: Authentic Zeblaze / Kriki OS boot splash
                self.draw_boot_splash(&p, center, screen_r);
            }
        } else if show_face {
            // Mock Kriki OS watch UI override
            let fade = self
                .display_ready_at
                .map(|t| (t.elapsed().as_secs_f32() / 0.35).clamp(0.0, 1.0))
                .unwrap_or(1.0);
            self.watch_os.draw_screen(
                &p,
                center,
                screen_r,
                &self.face_mgr,
                &self.face_texture,
                fade,
                self.battery_pct,
            );
        } else if self.worker.snap.boot_ok && self.worker.snap.boot_stage != BootStage::Faulted {
            self.draw_boot_splash(&p, center, screen_r);
        }

        let snap = &self.worker.snap;
        let booted = snap.boot_stage >= BootStage::KernelReady
            && snap.boot_stage != BootStage::Faulted;
        let accent = if !snap.boot_ok || snap.boot_stage == BootStage::Faulted {
            Color32::from_rgb(248, 113, 113)
        } else if snap.loop_pc.is_some() {
            Color32::from_rgb(251, 191, 36)
        } else if snap.stop_reason.is_some() {
            Color32::from_rgb(248, 113, 113)
        } else if booted || snap.running {
            Color32::from_rgb(52, 211, 153)
        } else {
            Color32::from_rgb(96, 165, 250)
        };

        let force_hud = !snap.boot_ok || snap.boot_stage == BootStage::Faulted;
        if !self.show_hud_overlay && !force_hud {
            return;
        }

        // Subtle ring & dimmed backdrop when diagnostic HUD overlay is active
        p.circle_stroke(center, screen_r - 2.0, Stroke::new(2.0_f32, accent));
        if self.fb_texture.is_some() || show_face {
            p.circle_filled(
                center,
                screen_r - 3.0,
                Color32::from_rgba_unmultiplied(2, 4, 8, 168),
            );
        }

        // Top bootloader badge
        let slot_label = match snap.staged_slot {
            Some(Slot::A) => "Slot A",
            Some(Slot::B) => "Slot B",
            None => "Rejected",
        };
        let badge_text = if snap.boot_ok {
            format!("0x{:08x} · CRC OK · {}", snap.ota_magic, slot_label)
        } else {
            format!("0x{:08x} · BOOT FAIL", snap.ota_magic)
        };
        p.text(
            Pos2::new(center.x, center.y - 98.0),
            Align2::CENTER_CENTER,
            badge_text,
            FontId::monospace(10.5),
            if snap.boot_ok {
                Color32::from_rgb(52, 211, 153)
            } else {
                Color32::from_rgb(248, 113, 113)
            },
        );

        let headline = if !snap.boot_ok {
            "BOOT REJECTED"
        } else if snap.loop_pc.is_some() {
            "POLL STALL"
        } else if snap.stop_reason.is_some() {
            "CPU HALTED"
        } else if snap.boot_stage == BootStage::DisplayReady {
            "DISPLAY READY"
        } else if booted {
            "OS BOOTED"
        } else if snap.running {
            "BOOTING..."
        } else if snap.total_steps == 0 {
            "READY TO BOOT"
        } else {
            "PAUSED"
        };
        p.text(
            Pos2::new(center.x, center.y - 48.0),
            Align2::CENTER_CENTER,
            headline,
            FontId::proportional(24.0),
            accent,
        );

        let subtitle = if snap.boot_stage == BootStage::DisplayReady {
            if self.fb_texture.is_some() {
                "LVGL PSRAM Framebuffer"
            } else {
                "GPU On · Watch Face Compositor"
            }
        } else if booted {
            "Zephyr OS · uart:~$"
        } else {
            "Kriki OS · ATS3085S (466×466)"
        };
        p.text(
            Pos2::new(center.x, center.y - 22.0),
            Align2::CENTER_CENTER,
            subtitle,
            FontId::monospace(11.0),
            Color32::from_rgb(148, 163, 184),
        );

        let sp = snap.regs[13];
        let pc = snap.pc as u32;
        p.text(
            Pos2::new(center.x, center.y + 12.0),
            Align2::CENTER_CENTER,
            format!("PC  0x{pc:08x}"),
            FontId::monospace(15.0),
            Color32::from_rgb(226, 232, 240),
        );
        p.text(
            Pos2::new(center.x, center.y + 34.0),
            Align2::CENTER_CENTER,
            format!("SP  0x{sp:08x}"),
            FontId::monospace(13.0),
            Color32::from_rgb(148, 163, 184),
        );

        p.text(
            Pos2::new(center.x, center.y + 68.0),
            Align2::CENTER_CENTER,
            format!(
                "STEPS {}  ·  MMIO {}  ·  WFI {}",
                snap.total_steps, snap.total_mmio_ops, snap.idle_wfi_hits
            ),
            FontId::monospace(10.5),
            Color32::from_rgb(125, 211, 252),
        );

        if let Some(reason) = &snap.stop_reason {
            let short = if reason.len() > 38 {
                format!("{}…", &reason[..37])
            } else {
                reason.clone()
            };
            p.text(
                Pos2::new(center.x, center.y + 102.0),
                Align2::CENTER_CENTER,
                short,
                FontId::monospace(10.0),
                Color32::from_rgb(253, 224, 71),
            );
        } else {
            p.text(
                Pos2::new(center.x, center.y + 102.0),
                Align2::CENTER_CENTER,
                format!(
                    "HW {} (0x{:04x}) · {} B",
                    snap.ota_dev_id, snap.ota_dev_id, snap.ota_len
                ),
                FontId::monospace(10.0),
                Color32::from_rgb(100, 116, 139),
            );
        }
    }

}
