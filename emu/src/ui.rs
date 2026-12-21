use crate::cpu::EmulatorSession;
use crate::flash::Slot;
use crate::mmio::describe_addr;
use crate::ota::OtaImage;
use anyhow::{anyhow, Result};
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use std::path::PathBuf;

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
    show_hud_overlay: bool,
}

impl KronoEmuApp {
    fn new(ota_path: PathBuf) -> Result<Self> {
        let ota = OtaImage::from_file(&ota_path)?;
        let session = EmulatorSession::new(ota)?;
        Ok(Self {
            session,
            ota_path,
            active_tab: RightTab::BootloaderFlash,
            override_addr: String::from("0x40000000"),
            override_val: String::from("0x00000001"),
            override_status: String::new(),
            fb_texture: None,
            last_fb_frame: 0,
            show_hud_overlay: true,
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

    fn draw_watch_bezel(&self, ui: &mut egui::Ui) {
        let desired = Vec2::new(370.0, 380.0);
        let (rect, _resp) = ui.allocate_exact_size(desired, Sense::hover());
        let p = ui.painter_at(rect);
        let center = rect.center();

        // Outer metallic crown at ~2 o'clock
        let crown_pos = Pos2::new(center.x + 178.0, center.y - 44.0);
        let crown_rect = Rect::from_center_size(crown_pos, Vec2::new(18.0, 42.0));
        p.rect_filled(crown_rect, CornerRadius::same(5), Color32::from_rgb(95, 104, 118));
        p.rect_stroke(
            crown_rect,
            CornerRadius::same(5),
            Stroke::new(1.5_f32, Color32::from_rgb(160, 172, 188)),
            StrokeKind::Middle,
        );

        // Side button at ~4 o'clock
        let btn_pos = Pos2::new(center.x + 174.0, center.y + 62.0);
        let btn_rect = Rect::from_center_size(btn_pos, Vec2::new(12.0, 32.0));
        p.rect_filled(btn_rect, CornerRadius::same(4), Color32::from_rgb(150, 48, 48));

        // Metallic watch bezel rings
        p.circle_filled(center, 180.0, Color32::from_rgb(38, 43, 52));
        p.circle_stroke(center, 180.0, Stroke::new(2.0_f32, Color32::from_rgb(112, 122, 138)));
        p.circle_filled(center, 168.0, Color32::from_rgb(18, 21, 27));
        p.circle_stroke(center, 168.0, Stroke::new(1.5_f32, Color32::from_rgb(64, 72, 86)));

        // AMOLED circular screen (466x466 virtual display scaled down)
        let screen_r = 158.0;
        p.circle_filled(center, screen_r, Color32::from_rgb(2, 4, 8));

        if let Some(tex) = &self.fb_texture {
            let fb_rect = Rect::from_center_size(center, Vec2::splat(screen_r * 2.0));
            p.image(
                tex.id(),
                fb_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        let booted = self.session.logs.iter().any(|l| l.contains("uart:~$"));
        let accent = if !self.session.boot_ok {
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

        // Subtle boot progress / pulse ring inside AMOLED
        p.circle_stroke(center, screen_r - 6.0, Stroke::new(2.5_f32, accent));

        if self.fb_texture.is_some() && !self.show_hud_overlay {
            return;
        }
        if self.fb_texture.is_some() {
            p.circle_filled(
                center,
                screen_r - 8.0,
                Color32::from_rgba_unmultiplied(2, 4, 8, 120),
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

        // Main status headline
        let headline = if !self.session.boot_ok {
            "BOOT REJECTED"
        } else if self.session.loop_pc.is_some() {
            "POLL STALL"
        } else if self.session.stop_reason.is_some() {
            "CPU HALTED"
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

        // Brand subtitle
        let subtitle = if booted {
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

        // Live CPU telemetry on watch face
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

        // Steps & MMIO pulse
        let mmio_ops = self.session.total_mmio_ops();
        p.text(
            Pos2::new(center.x, center.y + 68.0),
            Align2::CENTER_CENTER,
            format!("STEPS {}  ·  MMIO {}", self.session.total_steps, mmio_ops),
            FontId::monospace(11.5),
            Color32::from_rgb(125, 211, 252),
        );

        // Stop reason / fault banner at bottom of watch screen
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
                format!("HW {} (0x{:04x}) · {} B", self.session.ota.dev_id, self.session.ota.dev_id, self.session.ota.raw.len()),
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
        if self.session.running {
            let _ = self.session.step_n(25_000);
            ctx.request_repaint();
        }

        let (fb_addr, fb_frame) = self.session.fb_info();
        if fb_addr.is_some() && (fb_frame != self.last_fb_frame || self.fb_texture.is_none()) {
            if let Some(rgba) = self.session.read_framebuffer_rgba(466, 466) {
                let img = ColorImage::from_rgba_unmultiplied([466, 466], &rgba);
                self.fb_texture = Some(ctx.load_texture("watch_fb", img, TextureOptions::LINEAR));
                self.last_fb_frame = fb_frame;
            }
        }

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Krono Virtual Watch");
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
                ui.add_space(14.0);
                ui.separator();
                ui.add_space(10.0);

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
                    if ui.add_sized([250.0, 30.0], egui::Button::new("↺ Reset Emulator")).clicked() {
                        let _ = self.session.reset();
                        self.fb_texture = None;
                        self.last_fb_frame = 0;
                    }
                    ui.checkbox(&mut self.show_hud_overlay, "HUD Overlay");
                });

                ui.add_space(14.0);
                ui.weak(format!(
                    "Reset: 0x{:08x}  |  Initial SP: 0x{:08x}",
                    self.session.ota.vectors.reset_handler, self.session.ota.vectors.initial_sp
                ));
                ui.weak(format!(
                    "VTOR:  0x10000200  |  Entry: {} ({} B)",
                    self.session.ota.entry0_name, self.session.ota.entry0_size
                ));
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

pub fn launch_ui(ota_path: PathBuf) -> Result<()> {
    let app = KronoEmuApp::new(ota_path)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([960.0, 620.0]),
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
