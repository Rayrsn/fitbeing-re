mod panels;
mod watch_bezel;

use crate::cpu::{BootStage, EmulatorSession};
use crate::ota::OtaImage;
use crate::watch_os::{WatchAction, WatchOsState};
use crate::watchface::{WatchFaceManager, FACE_SIZE};
use anyhow::{anyhow, Result};
use eframe::egui::{self, Color32, ColorImage, Pos2, TextureHandle, TextureOptions};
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
    last_surf_sig: u64,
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
    last_rtc_tick: Option<Instant>,
    vsync_until: Option<Instant>,
    pair_finish_at: Option<Instant>,
    last_vsync_tick: Option<Instant>,
    last_touch_xy: Option<(u16, u16)>,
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
        session.set_skip_oobe(false);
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
            last_surf_sig: 0,
            prefer_real_fb: true,
            skip_oobe: false,
            face_mgr,
            face_texture: None,
            last_face_key: (usize::MAX, false, 99, 99),
            show_hud_overlay: false,
            aod_dimmed: false,
            battery_pct: 78,
            boot_started_at: Instant::now(),
            display_ready_at: None,
            last_rtc_tick: None,
            vsync_until: None,
            pair_finish_at: None,
            last_vsync_tick: None,
            last_touch_xy: None,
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
                self.session.set_battery_pct(self.battery_pct);
                self.session.running = self.session.boot_ok;
                self.fb_texture = None;
                self.last_fb_frame = 0;
                self.last_surf_sig = 0;
                self.boot_started_at = Instant::now();
                self.display_ready_at = None;
                self.last_rtc_tick = None;
                self.vsync_until = None;
                self.pair_finish_at = None;
                self.last_vsync_tick = None;
                self.last_touch_xy = None;
                self.watch_os.reset();
                self.aod_dimmed = false;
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
        let (_fb_addr, fb_frame) = self.session.fb_info();
        if self.session.running {
            if self.session.boot_stage != BootStage::DisplayReady
                || (self.prefer_real_fb && fb_frame < 8 && self.session.total_steps < 200_000_000)
            {
                // Run full-speed bursts for ~40ms per UI frame until the real launcher/watchface
                // finishes painting its initial 466x466 PSRAM frames (otherwise each 1ms `wfi`
                // yields back to egui's 60 Hz vsync, making 1,170 bursts take 30-40+ seconds).
                let frame_start = Instant::now();
                while frame_start.elapsed() < Duration::from_millis(40)
                    && self.session.stop_reason.is_none()
                {
                    let (_, cur_frame) = self.session.fb_info();
                    if self.session.boot_stage == BootStage::DisplayReady
                        && (!self.prefer_real_fb
                            || cur_frame >= 8
                            || self.session.total_steps >= 200_000_000)
                    {
                        break;
                    }
                    let _ = self.session.step_n(250_000);
                }
                ctx.request_repaint();
            } else {
                let _ = self.session.step_n(60_000);
                // After displaying the real "Well Done" bind_result_view for ~2s, finish the
                // transition into launcher (dial_ui, view 59) via the firmware's bind_result_done().
                if let Some(deadline) = self.pair_finish_at {
                    if Instant::now() >= deadline && self.session.is_idle_wfi() {
                        self.pair_finish_at = None;
                        if self.session.finish_pair() {
                            self.vsync_until = Some(Instant::now() + Duration::from_secs(3));
                        }
                    } else {
                        ctx.request_repaint_after(Duration::from_millis(16));
                    }
                }
                // Pump the firmware's ui_service display vsync callback (0x1007_da10) and LVGL
                // task_handler after touch/drag interactions so view_cache slide animations (OOBE
                // Page 1 -> QR Page 2, watchface carousel) finish smoothly on both OOBE and main UI.
                let vsync_active = self.prefer_real_fb
                    && self
                        .vsync_until
                        .map(|deadline| Instant::now() < deadline)
                        .unwrap_or(false);
                if vsync_active && self.session.is_idle_wfi() {
                    let due = self
                        .last_vsync_tick
                        .map(|t| t.elapsed() >= Duration::from_millis(16))
                        .unwrap_or(true);
                    if due {
                        self.last_vsync_tick = Some(Instant::now());
                        let _ = self.session.tick_ui_vsync();
                        let _ = self.session.pump_lvgl_task_handler();
                    }
                    ctx.request_repaint_after(Duration::from_millis(16));
                }
                // Tick the real firmware watchface once per wall-clock second when idle at `wfi`
                // so we never re-enter LVGL mid-frame (prevents lv_mem_buf_get OOM crashes).
                if self.prefer_real_fb && self.skip_oobe && self.session.is_idle_wfi() {
                    let now = Instant::now();
                    if let Some(last) = self.last_rtc_tick {
                        if last.elapsed() >= Duration::from_secs(1) {
                            let elapsed_ms = last.elapsed().as_millis().clamp(1, 5_000) as u32;
                            self.last_rtc_tick = Some(now);
                            let _ = self.session.tick_watchface(elapsed_ms);
                        }
                    } else {
                        self.last_rtc_tick = Some(now);
                    }
                }
                if !vsync_active && !self.watch_os.needs_animation_repaint() {
                    ctx.request_repaint_after(Duration::from_millis(33));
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
        let surf_sig = self.session.view_surface_signature();
        // Refresh whenever a new SDMA2/DE write completes OR view_cache surface offsets slide.
        if fb_addr.is_some()
            && (fb_frame != self.last_fb_frame
                || surf_sig != self.last_surf_sig
                || self.fb_texture.is_none())
        {
            if let Some(rgba) = self.session.read_framebuffer_rgba(FACE_SIZE, FACE_SIZE) {
                let img = ColorImage::from_rgba_unmultiplied([FACE_SIZE, FACE_SIZE], &rgba);
                self.fb_texture = Some(ctx.load_texture("watch_fb", img, TextureOptions::LINEAR));
                self.last_fb_frame = fb_frame;
                self.last_surf_sig = surf_sig;
            }
        }

        self.refresh_face_texture(ctx);

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Krono Virtual Watch");
                ui.separator();
                let stage_str = match self.session.boot_stage {
                    BootStage::Bootloader => "Bootloader".to_string(),
                    BootStage::ZephyrInit => "Zephyr OS Booting".to_string(),
                    BootStage::KernelReady => "Kernel Ready (uart:~$)".to_string(),
                    BootStage::DisplayReady if self.prefer_real_fb && fb_frame < 8 => {
                        let pct = ((self.session.total_steps as f32 / 155_000_000.0) * 100.0)
                            .clamp(0.0, 99.0) as u32;
                        format!("Loading Watchface… {pct}% ({}M steps)", self.session.total_steps / 1_000_000)
                    }
                    BootStage::DisplayReady => "Display Ready ([GPU] power on)".to_string(),
                    BootStage::Faulted => "Faulted".to_string(),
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
            .exact_width(420.0)
            .resizable(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(12.0);
                    self.draw_watch_bezel(ui);
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        let run_label = if self.session.running { "⏸ Pause" } else { "▶ Run" };
                        if ui.add_sized([86.0, 30.0], egui::Button::new(run_label)).clicked() {
                            if !self.session.running && self.session.loop_pc.is_some() {
                                self.session.clear_stall();
                            }
                            self.session.running = !self.session.running;
                        }
                        if ui.add_sized([74.0, 30.0], egui::Button::new("Step ×1")).clicked() {
                            self.session.running = false;
                            let _ = self.session.step_n(1);
                        }
                        if ui.add_sized([88.0, 30.0], egui::Button::new("Step ×100")).clicked() {
                            self.session.running = false;
                            let _ = self.session.step_n(100);
                        }
                        if ui.add_sized([84.0, 30.0], egui::Button::new("Step ×5k")).clicked() {
                            self.session.running = false;
                            let _ = self.session.step_n(5_000);
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add_sized([156.0, 30.0], egui::Button::new("↺ Reboot Watch")).clicked() {
                            self.apply_watch_action(WatchAction::RebootWatch);
                        }
                        if self.prefer_real_fb
                            && !self.skip_oobe
                            && self.session.boot_stage == BootStage::DisplayReady
                        {
                            let pair_btn = egui::Button::new(
                                egui::RichText::new("Pair (FitBeing)")
                                    .color(Color32::from_rgb(10, 12, 16))
                                    .strong(),
                            )
                            .fill(Color32::from_rgb(52, 211, 153));
                            if ui.add_sized([156.0, 30.0], pair_btn).clicked()
                                && self.session.simulate_pair()
                            {
                                self.vsync_until = Some(Instant::now() + Duration::from_secs(5));
                                self.pair_finish_at = Some(Instant::now() + Duration::from_secs(2));
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.checkbox(&mut self.show_hud_overlay, "HUD Overlay").changed() {
                            self.watch_os.hud_active = self.show_hud_overlay;
                        }
                        ui.checkbox(&mut self.prefer_real_fb, "Real FW FB");
                        if ui.checkbox(&mut self.skip_oobe, "Skip OOBE").changed() {
                            self.session.set_skip_oobe(self.skip_oobe);
                        }
                        if ui.checkbox(&mut self.aod_dimmed, "AOD Dim").changed() {
                            self.watch_os.aod_dimmed = self.aod_dimmed;
                        }
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Watch Face:");
                        let selected_label = self.face_mgr.active_label().to_string();
                        let mut next_idx = self.face_mgr.selected_idx;
                        egui::ComboBox::from_id_salt("watch_face_combo")
                            .width(260.0)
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
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Touch/Swipe screen · Scroll/Click Crown · 2nd Btn: Workouts (Hold: HUD)",
                            )
                            .weak()
                            .small(),
                        )
                        .wrap(),
                    );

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

pub(super) fn parse_hex_or_dec(s: &str) -> Result<u64> {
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
            .with_inner_size([1220.0, 760.0])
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
