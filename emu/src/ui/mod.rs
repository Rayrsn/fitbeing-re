mod harness;
mod panels;
mod watch_bezel;
mod worker;

use crate::cpu::BootStage;
use crate::watch_os::{WatchAction, WatchOsState};
use crate::watchface::{WatchFaceManager, FACE_SIZE};
use anyhow::{anyhow, Result};
use eframe::egui::{self, Color32, ColorImage, Pos2, TextureHandle, TextureOptions};
use harness::GuiHarness;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use worker::{EmuCmd, EmuWorker};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightTab {
    BootloaderFlash,
    CpuMmio,
    BootConsole,
}

struct KronoEmuApp {
    worker: EmuWorker,
    ota_path: PathBuf,
    active_tab: RightTab,
    override_addr: String,
    override_val: String,
    override_status: String,
    fb_texture: Option<TextureHandle>,
    prefer_real_fb: bool,
    skip_oobe: bool,
    paired: bool,
    face_mgr: WatchFaceManager,
    face_texture: Option<TextureHandle>,
    last_face_key: (usize, bool, u32, u32),
    show_hud_overlay: bool,
    aod_dimmed: bool,
    battery_pct: u8,
    boot_started_at: Instant,
    display_ready_at: Option<Instant>,
    last_touch_xy: Option<(u16, u16)>,
    watch_os: WatchOsState,
    // Gesture tracking
    screen_press_start: Option<(Pos2, Instant)>,
    screen_long_fired: bool,
    crown_press_start: Option<Instant>,
    crown_long_fired: bool,
    btn_press_start: Option<Instant>,
    btn_long_fired: bool,
    harness: Option<GuiHarness>,
}

impl KronoEmuApp {
    fn new(
        ota_path: PathBuf,
        explicit_face: Option<PathBuf>,
        skip_oobe: bool,
        nor_path: Option<PathBuf>,
        harness: Option<GuiHarness>,
    ) -> Result<Self> {
        let battery_pct = 78;
        let prefer_real_fb = true;
        let worker =
            EmuWorker::spawn_with_nor(ota_path.clone(), skip_oobe, battery_pct, prefer_real_fb, nor_path)?;
        let face_mgr = WatchFaceManager::discover(&ota_path, explicit_face.as_deref());
        Ok(Self {
            worker,
            ota_path,
            active_tab: RightTab::BootConsole,
            override_addr: String::from("0x40000000"),
            override_val: String::from("0x00000001"),
            override_status: String::new(),
            fb_texture: None,
            prefer_real_fb,
            skip_oobe,
            paired: false,
            face_mgr,
            face_texture: None,
            last_face_key: (usize::MAX, false, 99, 99),
            show_hud_overlay: false,
            aod_dimmed: false,
            battery_pct,
            boot_started_at: Instant::now(),
            display_ready_at: None,
            last_touch_xy: None,
            watch_os: WatchOsState::new(),
            screen_press_start: None,
            screen_long_fired: false,
            crown_press_start: None,
            crown_long_fired: false,
            btn_press_start: None,
            btn_long_fired: false,
            harness,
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
                self.worker.send(EmuCmd::Reset {
                    skip_oobe: self.skip_oobe,
                    battery_pct: self.battery_pct,
                });
                self.fb_texture = None;
                self.boot_started_at = Instant::now();
                self.display_ready_at = None;
                self.paired = false;
                self.last_touch_xy = None;
                self.watch_os.reset();
                self.aod_dimmed = false;
            }
        }
    }
}

impl eframe::App for KronoEmuApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(h) = self.harness.as_mut() {
            h.queue_raw_events(raw_input);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let frame_t0 = Instant::now();

        // Pull latest immutable snapshot from the background emulator thread (never blocks).
        let new_fb = self.worker.poll_snapshot();
        self.paired = self.worker.snap.paired;
        self.skip_oobe = self.worker.snap.skip_oobe;

        if let Some(h) = self.harness.as_mut() {
            h.begin_frame(
                self.worker.snap.total_steps,
                self.worker.snap.idle_wfi_hits,
                self.worker.snap.fb_seq,
            );
        }

        if let Some(rgba) = new_fb {
            let ft0 = Instant::now();
            let img = ColorImage::from_rgba_unmultiplied([FACE_SIZE, FACE_SIZE], &rgba);
            self.fb_texture = Some(ctx.load_texture("watch_fb", img, TextureOptions::LINEAR));
            if let Some(h) = self.harness.as_mut() {
                h.cur_metrics.fb_ms += ft0.elapsed().as_secs_f32() * 1000.0;
            }
        }

        self.watch_os.tick();
        if self.worker.snap.running {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if self.watch_os.needs_animation_repaint() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        if self.worker.snap.boot_stage == BootStage::DisplayReady && self.display_ready_at.is_none() {
            self.display_ready_at = Some(Instant::now());
        }
        if let Some(t) = self.display_ready_at {
            if t.elapsed() < Duration::from_millis(450) {
                ctx.request_repaint();
            }
        }

        self.refresh_face_texture(ctx);

        let fb_frame = self.worker.snap.fb_seq;
        let boot_stage = self.worker.snap.boot_stage;
        let total_steps = self.worker.snap.total_steps;
        let running = self.worker.snap.running;
        let has_loop = self.worker.snap.loop_pc.is_some();

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Krono Virtual Watch");
                ui.separator();
                let stage_str = match boot_stage {
                    BootStage::Bootloader => "Bootloader".to_string(),
                    BootStage::ZephyrInit => "Zephyr OS Booting".to_string(),
                    BootStage::KernelReady => "Kernel Ready (uart:~$)".to_string(),
                    BootStage::DisplayReady if self.prefer_real_fb && fb_frame < 8 => {
                        let pct = ((total_steps as f32 / 155_000_000.0) * 100.0)
                            .clamp(0.0, 99.0) as u32;
                        format!("Loading Watchface… {pct}% ({}M steps)", total_steps / 1_000_000)
                    }
                    BootStage::DisplayReady => "Display Ready ([GPU] power on)".to_string(),
                    BootStage::Faulted => "Faulted".to_string(),
                };
                ui.colored_label(
                    if boot_stage == BootStage::DisplayReady {
                        Color32::from_rgb(52, 211, 153)
                    } else if boot_stage == BootStage::Faulted {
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
                        let run_label = if running { "⏸ Pause" } else { "▶ Run" };
                        if ui.add_sized([86.0, 30.0], egui::Button::new(run_label)).clicked() {
                            if !running && has_loop {
                                self.worker.send(EmuCmd::ClearStall);
                            }
                            self.worker.send(EmuCmd::SetRunning(!running));
                        }
                        if ui.add_sized([74.0, 30.0], egui::Button::new("Step ×1")).clicked() {
                            self.worker.send(EmuCmd::StepN(1));
                        }
                        if ui.add_sized([88.0, 30.0], egui::Button::new("Step ×100")).clicked() {
                            self.worker.send(EmuCmd::StepN(100));
                        }
                        if ui.add_sized([84.0, 30.0], egui::Button::new("Step ×5k")).clicked() {
                            self.worker.send(EmuCmd::StepN(5_000));
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add_sized([156.0, 30.0], egui::Button::new("↺ Reboot Watch")).clicked() {
                            self.apply_watch_action(WatchAction::RebootWatch);
                        }
                        if self.prefer_real_fb
                            && !self.skip_oobe
                            && !self.paired
                            && boot_stage == BootStage::DisplayReady
                        {
                            let pair_btn = egui::Button::new(
                                egui::RichText::new("Pair (FitBeing)")
                                    .color(Color32::from_rgb(10, 12, 16))
                                    .strong(),
                            )
                            .fill(Color32::from_rgb(52, 211, 153));
                            if ui.add_sized([156.0, 30.0], pair_btn).clicked() {
                                self.worker.send(EmuCmd::SimulatePair);
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.checkbox(&mut self.show_hud_overlay, "HUD Overlay").changed() {
                            self.watch_os.hud_active = self.show_hud_overlay;
                        }
                        if ui.checkbox(&mut self.prefer_real_fb, "Real FW FB").changed() {
                            self.worker.send(EmuCmd::SetPreferRealFb(self.prefer_real_fb));
                        }
                        if ui.checkbox(&mut self.skip_oobe, "Skip OOBE").changed() {
                            self.worker.send(EmuCmd::SetSkipOobe(self.skip_oobe));
                        }
                        ui.add_enabled_ui(!self.prefer_real_fb, |ui| {
                            if ui.checkbox(&mut self.aod_dimmed, "AOD Dim").changed() {
                                self.watch_os.aod_dimmed = self.aod_dimmed;
                            }
                        });
                    });

                    ui.add_space(8.0);
                    ui.add_enabled_ui(!self.prefer_real_fb, |ui| {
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
                    });
                    if self.prefer_real_fb {
                        ui.weak("Watch Face & AOD Dim apply to Mock UI only (uncheck Real FW FB).");
                    }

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
                        self.worker.snap.vectors.reset_handler,
                        self.worker.snap.vectors.initial_sp
                    ));
                    ui.weak(format!(
                        "Steps: {}  |  WFI: {}  |  {:.1} MIPS  |  {:.1} FB/s",
                        self.worker.snap.total_steps,
                        self.worker.snap.idle_wfi_hits,
                        self.worker.snap.emu_mips,
                        self.worker.snap.emu_fps
                    ));
                    ui.weak(format!(
                        "Engines: M4F{} + GPU/DE ({} jobs) + BT ({}, {} acks{}){}",
                        if self.worker.snap.aot_active { "/AOT" } else { "" },
                        self.worker.snap.gpu_jobs,
                        if self.worker.snap.bt_adv {
                            "adv"
                        } else if self.worker.snap.bt_scan {
                            "scan"
                        } else if self.worker.snap.bt_ready {
                            "ready"
                        } else {
                            "idle"
                        },
                        self.worker.snap.bt_acks,
                        if self.worker.snap.bt_adv_bytes > 0 || self.worker.snap.bt_rsp_bytes > 0 {
                            format!(", {}+{}B", self.worker.snap.bt_adv_bytes, self.worker.snap.bt_rsp_bytes)
                        } else {
                            String::new()
                        },
                        self.worker
                            .snap
                            .topmost_view_id
                            .map(|v| format!(" · view {v}"))
                            .unwrap_or_default()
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

        self.tick_harness(ctx);
        if let Some(h) = self.harness.as_mut() {
            h.end_frame(frame_t0.elapsed().as_secs_f32() * 1000.0);
        }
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

pub fn launch_ui(
    ota_path: PathBuf,
    explicit_face: Option<PathBuf>,
    skip_oobe: bool,
    nor_path: Option<PathBuf>,
    script_path: Option<PathBuf>,
    screenshot_dir: Option<PathBuf>,
) -> Result<()> {
    let harness = GuiHarness::from_options(script_path.as_deref(), screenshot_dir.as_deref())?;
    let app = KronoEmuApp::new(ota_path, explicit_face, skip_oobe, nor_path, harness)?;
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
