use super::{parse_hex_or_dec, KronoEmuApp};
use crate::flash::Slot;
use crate::mmio::describe_addr;
use eframe::egui::{self, Color32};

impl KronoEmuApp {
    pub(super) fn draw_bootloader_tab(&self, ui: &mut egui::Ui) {
        ui.heading("Bootloader Verification (13 Checks)");
        ui.add_space(6.0);
        egui::Grid::new("boot_checks_grid")
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for (name, ok, detail) in &self.worker.snap.boot_checks {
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
        ui.heading(format!("Virtual A/B NOR Flash (Active: {:?})", self.worker.snap.flash.active_slot));
        ui.add_space(6.0);

        for part in &self.worker.snap.flash.partitions {
            let is_active = (self.worker.snap.flash.active_slot == Slot::A && part.name == "firmware_a")
                || (self.worker.snap.flash.active_slot == Slot::B && part.name == "firmware_b");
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
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{:<11} off=0x{:08x} size=0x{:06x} mirror={}",
                                part.name, part.offset, part.size, part.mirror_id
                            ))
                            .monospace(),
                        );
                        if is_active {
                            ui.colored_label(
                                Color32::from_rgb(52, 211, 153),
                                egui::RichText::new("★ ACTIVE").monospace().strong(),
                            );
                        }
                    });
                    if part.data_len > 0 {
                        ui.colored_label(
                            Color32::from_rgb(125, 211, 252),
                            egui::RichText::new(format!(
                                "            {} B · CRC 0x{:08x}",
                                part.data_len, part.crc32
                            ))
                            .monospace()
                            .small(),
                        );
                    }
                });
        }
        if !self.worker.snap.acpt_entries.is_empty() {
            ui.add_space(16.0);
            ui.separator();
            ui.add_space(8.0);
            ui.heading(format!(
                "Mounted 16 MiB SPI NOR (`ACPT` — {} Partitions)",
                self.worker.snap.acpt_entries.len()
            ));
            ui.add_space(6.0);
            egui::Grid::new("acpt_grid")
                .striped(true)
                .spacing([12.0, 3.0])
                .show(ui, |ui| {
                    for h in ["Name", "Type", "ID", "Mir", "Flag", "Offset", "Size", "Entry"] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for e in &self.worker.snap.acpt_entries {
                        ui.label(egui::RichText::new(&e.name).monospace().strong());
                        ui.label(egui::RichText::new(format!("{}", e.part_type)).monospace());
                        ui.label(egui::RichText::new(format!("{}", e.file_id)).monospace());
                        ui.label(egui::RichText::new(format!("{}", e.mirror_id)).monospace());
                        ui.label(egui::RichText::new(format!("0x{:02x}", e.flag)).monospace());
                        ui.label(egui::RichText::new(format!("0x{:08x}", e.offset)).monospace());
                        ui.label(egui::RichText::new(format!("{}K", e.size / 1024)).monospace());
                        ui.label(egui::RichText::new(format!("0x{:08x}", e.entry_offs)).monospace());
                        ui.end_row();
                    }
                });
        }
    }

    pub(super) fn draw_cpu_mmio_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("ARM Cortex-M4F Registers");
        ui.add_space(4.0);
        let regs = self.worker.snap.regs;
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
                        self.worker.send(super::worker::EmuCmd::SetMmioOverride(addr, val));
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

        let overrides = &self.worker.snap.overrides;
        if !overrides.is_empty() {
            ui.add_space(4.0);
            for &(addr, val) in overrides {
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
        ui.heading("Virtual Sensors & GNSS");
        {
            let mut s = self.worker.snap.sensors.clone();
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                changed |= ui.add(egui::Slider::new(&mut s.hr_bpm, 40..=200).text("HR bpm")).changed();
                changed |= ui.add(egui::Slider::new(&mut s.spo2_pct, 80..=100).text("SpO2 %")).changed();
                changed |= ui.add(egui::DragValue::new(&mut s.steps).prefix("Steps: ")).changed();
                changed |= ui.add(egui::Slider::new(&mut s.temp_c, 34.0..=41.0).text("Temp °C")).changed();
                changed |= ui.add(egui::Slider::new(&mut s.backlight_pct, 0..=100).text("BL %")).changed();
                changed |= ui.checkbox(&mut s.motor_on, "Motor").changed();
                ui.weak(format!("WDT kicks: {}", s.wdt_kicks));
                if ui.button("Inject GPS Fix").clicked() {
                    self.worker.send(crate::ui::worker::EmuCmd::PushGps {
                        lat_deg: 37.7749,
                        lon_deg: -122.4194,
                        sats: 9,
                    });
                }
                let dac_n = self.worker.snap.dac_pcm_buffered;
                let mut live_audio = self.worker.snap.live_audio;
                if ui.checkbox(&mut live_audio, "Live Audio").changed() {
                    self.worker.send(crate::ui::worker::EmuCmd::SetLiveAudio(live_audio));
                }
                if ui
                    .add_enabled(dac_n > 0, egui::Button::new(format!("Export WAV ({dac_n})")))
                    .clicked()
                {
                    self.worker.send(crate::ui::worker::EmuCmd::ExportDacWav {
                        path: std::path::PathBuf::from("/tmp/opencode/krono_dac_audio.wav"),
                        sample_rate: 16_000,
                    });
                }
            });
            if changed {
                self.worker.send(crate::ui::worker::EmuCmd::SetSensors {
                    hr_bpm: s.hr_bpm,
                    spo2_pct: s.spo2_pct,
                    steps: s.steps,
                    temp_c: s.temp_c,
                    backlight_pct: s.backlight_pct,
                    motor_on: s.motor_on,
                });
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        ui.columns(2, |cols| {
            cols[0].heading("Top MMIO Reads");
            let reads = &self.worker.snap.top_reads;
            if reads.is_empty() {
                cols[0].weak("No MMIO reads yet.");
            } else {
                for &(addr, cnt) in reads {
                    cols[0].label(
                        egui::RichText::new(format!("0x{addr:08x} ({cnt:5}x)  {}", describe_addr(addr))).monospace(),
                    );
                }
            }

            cols[1].heading("Top MMIO Writes");
            let writes = &self.worker.snap.top_writes;
            if writes.is_empty() {
                cols[1].weak("No MMIO writes yet.");
            } else {
                for &(addr, cnt) in writes {
                    cols[1].label(
                        egui::RichText::new(format!("0x{addr:08x} ({cnt:5}x)  {}", describe_addr(addr))).monospace(),
                    );
                }
            }
        });
    }

    pub(super) fn draw_console_tab(&self, ui: &mut egui::Ui) {
        ui.heading("Boot Console");
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .max_height(380.0)
            .show(ui, |ui| {
                for line in &self.worker.snap.logs {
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
        let recent = &self.worker.snap.recent_mmio;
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
