use crate::cpu::{BootStage, EmulatorSession};
use crate::flash::Slot;
use crate::mmio::describe_addr;
use crate::ota::OtaImage;
use crate::watch_os::{draw_crown_knurling, WatchAction, WatchOsState};
use crate::watchface::{WatchFaceManager, FACE_SIZE};
use anyhow::{anyhow, Result};
use chrono::{Local, Timelike};
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightTab {
    BootloaderFlash,
    CpuMmio,
    BootConsole,
}

struct KronoEmuApp {
    session: EmulatorSession,
    ota_path: PathBuf,
    active_tab: RightTab,
    override_addr: String,
    override_val: String,
    override_status: String,
    fb_texture: Option<TextureHandle>,
    last_fb_frame: usize,
    prefer_real_fb: bool,
    skip_oobe: bool,
    face_mgr: WatchFaceManager,
    face_texture: Option<TextureHandle>,
    last_face_key: (usize, bool, u32, u32),
    show_hud_overlay: bool,
    aod_dimmed: bool,
    battery_pct: u8,
    boot_started_at: Instant,
    display_ready_at: Option<Instant>,
    watch_os: WatchOsState,
    // Gesture tracking
    screen_press_start: Option<(Pos2, Instant)>,
    screen_long_fired: bool,
    crown_press_start: Option<Instant>,
    crown_long_fired: bool,
    btn_press_start: Option<Instant>,
    btn_long_fired: bool,
}

impl KronoEmuApp {
    fn new(ota_path: PathBuf, explicit_face: Option<PathBuf>) -> Result<Self> {
        let ota = OtaImage::from_file(&ota_path)?;
        let mut session = EmulatorSession::new(ota)?;
        session.set_skip_oobe(true);
        session.running = session.boot_ok;
        let face_mgr = WatchFaceManager::discover(&ota_path, explicit_face.as_deref());
        Ok(Self {
            session,
            ota_path,
            active_tab: RightTab::BootConsole,
            override_addr: String::from("0x40000000"),
            override_val: String::from("0x00000001"),
            override_status: String::new(),
            fb_texture: None,
            last_fb_frame: 0,
            prefer_real_fb: true,
            skip_oobe: true,
            face_mgr,
            face_texture: None,
            last_face_key: (usize::MAX, false, 99, 99),
            show_hud_overlay: false,
            aod_dimmed: false,
            battery_pct: 78,
            boot_started_at: Instant::now(),
            display_ready_at: None,
            watch_os: WatchOsState::new(),
            screen_press_start: None,
            screen_long_fired: false,
            crown_press_start: None,
            crown_long_fired: false,
            btn_press_start: None,
            btn_long_fired: false,
        })
    }

    fn apply_dark_theme(ctx: &egui::Context) {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(10, 12, 16);
        visuals.window_fill = Color32::from_rgb(14, 17, 22);
        visuals.extreme_bg_color = Color32::from_rgb(5, 7, 10);
        visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(20, 24, 32);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(28, 34, 46);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(40, 49, 66);
        visuals.widgets.active.bg_fill = Color32::from_rgb(24, 150, 110);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(34, 211, 153, 80);
        ctx.set_visuals(visuals);
    }

    fn refresh_face_texture(&mut self, ctx: &egui::Context) {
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

    fn draw_boot_splash(&self, p: &egui::Painter, center: Pos2, screen_r: f32) {
        let (stage_label, target_prog) = match self.session.boot_stage {
            BootStage::Bootloader => ("Verifying OTA 0xdeebeefa…", 0.18_f32),
            BootStage::ZephyrInit => ("Booting Zephyr OS…", 0.52_f32),
            BootStage::KernelReady => ("Initializing Display & GPU…", 0.84_f32),
            BootStage::DisplayReady => ("Starting Watch Face…", 1.0_f32),
            BootStage::Faulted => ("Boot Halted", 0.0_f32),
        };
        let step_prog = (self.session.total_steps as f32 / 3_500_000.0).clamp(0.0, 1.0);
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
            format!("{} steps · 0x{:08x}", self.session.total_steps, self.session.pc as u32),
            FontId::monospace(9.5),
            Color32::from_rgb(100, 116, 139),
        );
    }

    fn apply_watch_action(&mut self, action: WatchAction) {
        match action {
            WatchAction::None | WatchAction::FaceChanged => {}
            WatchAction::ToggleHud => {
                self.show_hud_overlay = !self.show_hud_overlay;
                self.watch_os.hud_active = self.show_hud_overlay;
            }
            WatchAction::ToggleAod => {
                self.aod_dimmed = self.watch_os.aod_dimmed;
            }
            WatchAction::RebootWatch => {
                let _ = self.session.reset();
                self.session.set_skip_oobe(self.skip_oobe);
                self.session.running = self.session.boot_ok;
                self.fb_texture = None;
                self.last_fb_frame = 0;
                self.boot_started_at = Instant::now();
                self.display_ready_at = None;
                self.watch_os.reset();
                self.aod_dimmed = false;
            }
        }
    }

    fn draw_watch_bezel(&mut self, ui: &mut egui::Ui) {
        let desired = Vec2::new(370.0, 380.0);
        let (rect, _resp) = ui.allocate_exact_size(desired, Sense::hover());
        let p = ui.painter_at(rect);
        let center = rect.center();
        let screen_r = 158.0;

        let splash_elapsed = self.boot_started_at.elapsed() >= Duration::from_millis(850);
        let interactive_ready = self.session.boot_ok
            && self.session.boot_stage == BootStage::DisplayReady
            && splash_elapsed
            && self.fb_texture.is_none();

        // Capture scroll wheel when hovering over the watch bezel or crown
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if interactive_ready && scroll_y.abs() > 0.1 {
            if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                if rect.expand(16.0).contains(pointer) {
                    let act = self
                        .watch_os
                        .handle_crown_scroll(scroll_y, &mut self.face_mgr);
                    self.apply_watch_action(act);
                }
            }
        }

        // Outer metallic crown at ~2 o'clock (click: launcher/home, hold: power menu, drag: scroll)
        let crown_pos = Pos2::new(center.x + 178.0, center.y - 44.0);
        let crown_rect = Rect::from_center_size(crown_pos, Vec2::new(18.0, 46.0));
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
                    let act = self.watch_os.handle_crown_long_press();
                    self.apply_watch_action(act);
                }
            }
        } else {
            self.crown_press_start = None;
            self.crown_long_fired = false;
        }
        if crown_resp.dragged() && interactive_ready {
            let dy = crown_resp.drag_delta().y;
            if dy.abs() > 0.1 {
                let act = self
                    .watch_os
                    .handle_crown_scroll(-dy * 2.5, &mut self.face_mgr);
                self.apply_watch_action(act);
            }
        }
        if crown_resp.clicked() && !self.crown_long_fired {
            if interactive_ready {
                let act = self.watch_os.handle_crown_click();
                self.apply_watch_action(act);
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
                let act = self.watch_os.handle_second_button_long_press();
                self.apply_watch_action(act);
            }
        } else {
            self.btn_press_start = None;
            self.btn_long_fired = false;
        }
        if btn_resp.clicked() && !self.btn_long_fired {
            if interactive_ready {
                let act = self.watch_os.handle_second_button_click();
                self.apply_watch_action(act);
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
                    if self.screen_press_start.is_none() {
                        self.screen_press_start = Some((pos, Instant::now()));
                        self.screen_long_fired = false;
                    } else if let Some((start_pos, t0)) = self.screen_press_start {
                        if !self.screen_long_fired
                            && (pos - start_pos).length() < 16.0
                            && t0.elapsed() >= Duration::from_millis(600)
                        {
                            self.screen_long_fired = true;
                            let ev = crate::watch_os::TouchEvent::LongPress(to_watch(pos));
                            let act = self.watch_os.handle_touch_event(ev, &mut self.face_mgr);
                            self.apply_watch_action(act);
                        }
                    }
                }
            } else if let Some((start_pos, t0)) = self.screen_press_start.take() {
                if !self.screen_long_fired {
                    let end_pos = ui
                        .input(|i| i.pointer.interact_pos())
                        .unwrap_or(start_pos);
                    let w_start = to_watch(start_pos);
                    let w_end = to_watch(end_pos);
                    let ev = WatchOsState::classify_gesture(w_start, w_end, t0.elapsed());
                    let act = self.watch_os.handle_touch_event(ev, &mut self.face_mgr);
                    self.apply_watch_action(act);
                }
                self.screen_long_fired = false;
            }
        }

        let show_face = self.session.boot_ok
            && self.session.boot_stage == BootStage::DisplayReady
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
            } else if self.session.boot_ok && self.session.boot_stage != BootStage::Faulted {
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
        } else if self.session.boot_ok && self.session.boot_stage != BootStage::Faulted {
            self.draw_boot_splash(&p, center, screen_r);
        }

        let booted = self.session.boot_stage >= BootStage::KernelReady
            && self.session.boot_stage != BootStage::Faulted;
        let accent = if !self.session.boot_ok || self.session.boot_stage == BootStage::Faulted {
            Color32::from_rgb(248, 113, 113)
        } else if self.session.loop_pc.is_some() {
            Color32::from_rgb(251, 191, 36)
        } else if self.session.stop_reason.is_some() {
            Color32::from_rgb(248, 113, 113)
        } else if booted || self.session.running {
            Color32::from_rgb(52, 211, 153)
        } else {
            Color32::from_rgb(96, 165, 250)
        };

        let force_hud = !self.session.boot_ok || self.session.boot_stage == BootStage::Faulted;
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
        let slot_label = match self.session.staged_slot {
            Some(Slot::A) => "Slot A",
            Some(Slot::B) => "Slot B",
            None => "Rejected",
        };
        let badge_text = if self.session.boot_ok {
            format!("0x{:08x} · CRC OK · {}", self.session.ota.magic, slot_label)
        } else {
            format!("0x{:08x} · BOOT FAIL", self.session.ota.magic)
        };
        p.text(
            Pos2::new(center.x, center.y - 98.0),
            Align2::CENTER_CENTER,
            badge_text,
            FontId::monospace(10.5),
            if self.session.boot_ok {
                Color32::from_rgb(52, 211, 153)
            } else {
                Color32::from_rgb(248, 113, 113)
            },
        );

        let headline = if !self.session.boot_ok {
            "BOOT REJECTED"
        } else if self.session.loop_pc.is_some() {
            "POLL STALL"
        } else if self.session.stop_reason.is_some() {
            "CPU HALTED"
        } else if self.session.boot_stage == BootStage::DisplayReady {
            "DISPLAY READY"
        } else if booted {
            "OS BOOTED"
        } else if self.session.running {
            "BOOTING..."
        } else if self.session.total_steps == 0 {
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

        let subtitle = if self.session.boot_stage == BootStage::DisplayReady {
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

        let regs = self.session.regs();
        let sp = regs[13];
        let pc = self.session.pc as u32;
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

        let mmio_ops = self.session.total_mmio_ops();
        p.text(
            Pos2::new(center.x, center.y + 68.0),
            Align2::CENTER_CENTER,
            format!(
                "STEPS {}  ·  MMIO {}  ·  WFI {}",
                self.session.total_steps, mmio_ops, self.session.idle_wfi_hits
            ),
            FontId::monospace(10.5),
            Color32::from_rgb(125, 211, 252),
        );

        if let Some(reason) = &self.session.stop_reason {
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
                    self.session.ota.dev_id,
                    self.session.ota.dev_id,
                    self.session.ota.raw.len()
                ),
                FontId::monospace(10.0),
                Color32::from_rgb(100, 116, 139),
            );
        }
    }

    fn draw_bootloader_tab(&self, ui: &mut egui::Ui) {
        ui.heading("Bootloader Verification (13 Checks)");
        ui.add_space(6.0);
        egui::Grid::new("boot_checks_grid")
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for (name, ok, detail) in &self.session.boot_checks {
                    let (tag, color) = if *ok {
                        ("PASS", Color32::from_rgb(52, 211, 153))
                    } else {
                        ("FAIL", Color32::from_rgb(248, 113, 113))
                    };
                    ui.colored_label(color, egui::RichText::new(format!("[{tag}]")).monospace().strong());
                    ui.label(egui::RichText::new(*name).strong());
                    ui.label(egui::RichText::new(detail).monospace());
                    ui.end_row();
                }
            });

        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);
        ui.heading(format!("Virtual A/B NOR Flash (Active: {:?})", self.session.flash.active_slot));
        ui.add_space(6.0);

        for part in &self.session.flash.partitions {
            let is_active = (self.session.flash.active_slot == Slot::A && part.name == "firmware_a")
                || (self.session.flash.active_slot == Slot::B && part.name == "firmware_b");
            let fill = if is_active {
                Color32::from_rgb(16, 72, 54)
            } else if part.data_len > 0 {
                Color32::from_rgb(30, 50, 72)
            } else {
                Color32::from_rgb(24, 28, 36)
            };
            egui::Frame::group(ui.style())
                .fill(fill)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let badge = if is_active { "★ ACTIVE" } else { "        " };
                        ui.label(
                            egui::RichText::new(format!(
                                "{:<11} off=0x{:08x} size=0x{:06x} mirror={} {}",
                                part.name, part.offset, part.size, part.mirror_id, badge
                            ))
                            .monospace(),
                        );
                        if part.data_len > 0 {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.colored_label(
                                    Color32::from_rgb(125, 211, 252),
                                    egui::RichText::new(format!("{} B · CRC 0x{:08x}", part.data_len, part.crc32)).monospace(),
                                );
                            });
                        }
                    });
                });
        }
    }

    fn draw_cpu_mmio_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("ARM Cortex-M4F Registers");
        ui.add_space(4.0);
        let regs = self.session.regs();
        let names = [
            "R0", "R1", "R2", "R3", "R4", "R5", "R6", "R7",
            "R8", "R9", "R10", "R11", "R12", "SP", "LR", "PC",
        ];
        egui::Grid::new("regs_grid")
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                for row in 0..4 {
                    for col in 0..4 {
                        let idx = row * 4 + col;
                        ui.label(
                            egui::RichText::new(format!("{:<3} 0x{:08x}", names[idx], regs[idx]))
                                .monospace()
                                .color(if idx >= 13 {
                                    Color32::from_rgb(125, 211, 252)
                                } else {
                                    Color32::from_rgb(226, 232, 240)
                                }),
                        );
                    }
                    ui.end_row();
                }
            });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.heading("MMIO Register Override");
        ui.horizontal(|ui| {
            ui.label("Addr:");
            ui.add(egui::TextEdit::singleline(&mut self.override_addr).desired_width(110.0));
            ui.label("Value:");
            ui.add(egui::TextEdit::singleline(&mut self.override_val).desired_width(110.0));
            if ui.button("Apply Override").clicked() {
                match (parse_hex_or_dec(&self.override_addr), parse_hex_or_dec(&self.override_val)) {
                    (Ok(addr), Ok(val)) => {
                        self.session.set_mmio_override(addr, val);
                        self.override_status = format!("Set 0x{addr:08x} = 0x{val:08x}");
                    }
                    _ => {
                        self.override_status = String::from("Invalid hex/decimal value");
                    }
                }
            }
        });
        if !self.override_status.is_empty() {
            ui.colored_label(Color32::from_rgb(52, 211, 153), &self.override_status);
        }

        let overrides = self.session.overrides();
        if !overrides.is_empty() {
            ui.add_space(4.0);
            for (addr, val) in overrides {
                ui.label(
                    egui::RichText::new(format!("  0x{addr:08x} -> 0x{val:08x}  ({})", describe_addr(addr)))
                        .monospace()
                        .small(),
                );
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        ui.columns(2, |cols| {
            cols[0].heading("Top MMIO Reads");
            let reads = self.session.top_reads(12);
            if reads.is_empty() {
                cols[0].weak("No MMIO reads yet.");
            } else {
                for (addr, cnt) in reads {
                    cols[0].label(
                        egui::RichText::new(format!("0x{addr:08x} ({cnt:5}x)  {}", describe_addr(addr))).monospace(),
                    );
                }
            }

            cols[1].heading("Top MMIO Writes");
            let writes = self.session.top_writes(12);
            if writes.is_empty() {
                cols[1].weak("No MMIO writes yet.");
            } else {
                for (addr, cnt) in writes {
                    cols[1].label(
                        egui::RichText::new(format!("0x{addr:08x} ({cnt:5}x)  {}", describe_addr(addr))).monospace(),
                    );
                }
            }
        });
    }

    fn draw_console_tab(&self, ui: &mut egui::Ui) {
        ui.heading("Boot Console");
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .max_height(380.0)
            .show(ui, |ui| {
                for line in &self.session.logs {
                    let color = if line.starts_with("[FAULT]") || line.contains("REJECTED") {
                        Color32::from_rgb(248, 113, 113)
                    } else if line.starts_with("[HALT]") {
                        Color32::from_rgb(251, 191, 36)
                    } else if line.starts_with("[ZEPHYR]") {
                        Color32::from_rgb(56, 189, 248)
                    } else if line.starts_with("[MMIO-AUTO]") {
                        Color32::from_rgb(192, 132, 252)
                    } else if line.starts_with("[FLASH]") || line.starts_with("[BOOT]") {
                        Color32::from_rgb(52, 211, 153)
                    } else {
                        Color32::from_rgb(203, 213, 225)
                    };
                    ui.colored_label(color, egui::RichText::new(line).monospace().size(12.0));
                }
            });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        ui.heading("Recent MMIO Activity");
        let recent = self.session.recent_mmio(12);
        if recent.is_empty() {
            ui.weak("No MMIO accesses yet.");
        } else {
            for a in recent {
                let op = if a.is_write { "W" } else { "R" };
                ui.label(
                    egui::RichText::new(format!(
                        "[{op}{}] pc=0x{:08x} addr=0x{:08x} val=0x{:08x}  {}",
                        a.size,
                        a.pc,
                        a.addr,
                        a.value,
                        describe_addr(a.addr)
                    ))
                    .monospace()
                    .size(11.5),
                );
            }
        }
    }
}

impl eframe::App for KronoEmuApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.watch_os.tick();
        if self.watch_os.needs_animation_repaint() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        if self.session.running {
            if self.session.boot_stage != BootStage::DisplayReady {
                let _ = self.session.step_n(120_000);
                ctx.request_repaint();
            } else {
                let _ = self.session.step_n(4_000);
                if !self.watch_os.needs_animation_repaint() {
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }
        }

        if self.session.boot_stage == BootStage::DisplayReady && self.display_ready_at.is_none() {
            self.display_ready_at = Some(Instant::now());
        }
        if let Some(t) = self.display_ready_at {
            if t.elapsed() < Duration::from_millis(450) {
                ctx.request_repaint();
            }
        }

        let (fb_addr, fb_frame) = self.session.fb_info();
        if fb_addr.is_some() && (fb_frame != self.last_fb_frame || self.fb_texture.is_none()) {
            if let Some(rgba) = self.session.read_framebuffer_rgba(FACE_SIZE, FACE_SIZE) {
                let img = ColorImage::from_rgba_unmultiplied([FACE_SIZE, FACE_SIZE], &rgba);
                self.fb_texture = Some(ctx.load_texture("watch_fb", img, TextureOptions::LINEAR));
                self.last_fb_frame = fb_frame;
            }
        }

        self.refresh_face_texture(ctx);

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Krono Virtual Watch");
                ui.separator();
                let stage_str = match self.session.boot_stage {
                    BootStage::Bootloader => "Bootloader",
                    BootStage::ZephyrInit => "Zephyr OS Booting",
                    BootStage::KernelReady => "Kernel Ready (uart:~$)",
                    BootStage::DisplayReady => "Display Ready ([GPU] power on)",
                    BootStage::Faulted => "Faulted",
                };
                ui.colored_label(
                    if self.session.boot_stage == BootStage::DisplayReady {
                        Color32::from_rgb(52, 211, 153)
                    } else if self.session.boot_stage == BootStage::Faulted {
                        Color32::from_rgb(248, 113, 113)
                    } else {
                        Color32::from_rgb(125, 211, 252)
                    },
                    stage_str,
                );
                ui.separator();
                ui.label(egui::RichText::new(self.ota_path.display().to_string()).monospace().small());
            });
        });

        egui::SidePanel::left("watch_panel")
            .exact_width(396.0)
            .resizable(false)
            .show(ctx, |ui| {
                ui.add_space(16.0);
                self.draw_watch_bezel(ui);
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    let run_label = if self.session.running { "⏸ Pause" } else { "▶ Run" };
                    if ui.add_sized([92.0, 32.0], egui::Button::new(run_label)).clicked() {
                        if !self.session.running && self.session.loop_pc.is_some() {
                            self.session.clear_stall();
                        }
                        self.session.running = !self.session.running;
                    }
                    if ui.add_sized([80.0, 32.0], egui::Button::new("Step ×1")).clicked() {
                        self.session.running = false;
                        let _ = self.session.step_n(1);
                    }
                    if ui.add_sized([92.0, 32.0], egui::Button::new("Step ×100")).clicked() {
                        self.session.running = false;
                        let _ = self.session.step_n(100);
                    }
                    if ui.add_sized([86.0, 32.0], egui::Button::new("Step ×5k")).clicked() {
                        self.session.running = false;
                        let _ = self.session.step_n(5_000);
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_sized([152.0, 30.0], egui::Button::new("↺ Reboot Watch")).clicked() {
                        self.apply_watch_action(WatchAction::RebootWatch);
                    }
                    if ui.checkbox(&mut self.show_hud_overlay, "HUD Overlay").changed() {
                        self.watch_os.hud_active = self.show_hud_overlay;
                    }
                    ui.checkbox(&mut self.prefer_real_fb, "Real FW FB");
                    if ui.checkbox(&mut self.skip_oobe, "Skip OOBE").changed() {
                        self.session.set_skip_oobe(self.skip_oobe);
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Watch Face:");
                    let selected_label = self.face_mgr.active_label().to_string();
                    let mut next_idx = self.face_mgr.selected_idx;
                    egui::ComboBox::from_id_salt("watch_face_combo")
                        .width(265.0)
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for (i, face) in self.face_mgr.faces.iter().enumerate() {
                                ui.selectable_value(&mut next_idx, i, &face.label);
                            }
                        });
                    if next_idx != self.face_mgr.selected_idx {
                        self.face_mgr.select(next_idx);
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut self.aod_dimmed, "AOD Dim").changed() {
                        self.watch_os.aod_dimmed = self.aod_dimmed;
                    }
                });
                ui.weak("Touch/Swipe screen · Scroll/Click Crown · 2nd Btn: Workouts (Hold: HUD)");

                ui.add_space(10.0);
                ui.weak(format!(
                    "Reset: 0x{:08x}  |  Initial SP: 0x{:08x}",
                    self.session.ota.vectors.reset_handler, self.session.ota.vectors.initial_sp
                ));
                ui.weak(format!(
                    "Steps: {}  |  Idle WFI ticks: {}",
                    self.session.total_steps, self.session.idle_wfi_hits
                ));
                if self.fb_texture.is_none() {
                    ui.weak("Face rendered from watchface sprites (OTA lacks /NOR:A).");
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.active_tab, RightTab::BootloaderFlash, "Bootloader & Flash");
                ui.selectable_value(&mut self.active_tab, RightTab::CpuMmio, "CPU & MMIO");
                ui.selectable_value(&mut self.active_tab, RightTab::BootConsole, "Boot Console");
            });
            ui.separator();
            ui.add_space(8.0);

            egui::ScrollArea::vertical().show(ui, |ui| match self.active_tab {
                RightTab::BootloaderFlash => self.draw_bootloader_tab(ui),
                RightTab::CpuMmio => self.draw_cpu_mmio_tab(ui),
                RightTab::BootConsole => self.draw_console_tab(ui),
            });
        });
    }
}

fn parse_hex_or_dec(s: &str) -> Result<u64> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        Ok(u64::from_str_radix(hex, 16)?)
    } else {
        Ok(trimmed.parse()?)
    }
}

pub fn launch_ui(ota_path: PathBuf, explicit_face: Option<PathBuf>) -> Result<()> {
    let app = KronoEmuApp::new(ota_path, explicit_face)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Krono Virtual Watch — ATS3085S Bootloader & Cortex-M4F Emulator",
        options,
        Box::new(|cc| {
            KronoEmuApp::apply_dark_theme(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow!("eframe error: {e}"))
}
