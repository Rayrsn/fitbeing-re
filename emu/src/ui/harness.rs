use super::worker::EmuCmd;
use super::{KronoEmuApp, RightTab};
use crate::cpu::BootStage;
use eframe::egui::{self, Event, PointerButton, Pos2, Rect, ViewportCommand};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub(super) enum ScriptStep {
    WaitReady,
    WaitMs(u64),
    Move(f32, f32),
    Down(f32, f32),
    Up(f32, f32),
    Tap(f32, f32),
    Swipe {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        steps: usize,
    },
    Pair,
    Key(u32),
    Scroll(i16),
    Tab(RightTab),
    Screenshot(String),
    Quit,
}

#[derive(Debug, Default, Clone)]
pub(super) struct FrameMetrics {
    pub frame: usize,
    pub wall_ms: f32,
    pub step_ms: f32,
    pub vsync_ms: f32,
    pub rtc_ms: f32,
    pub fb_ms: f32,
    pub touch_ms: f32,
    pub steps: usize,
    pub idle_wfi: usize,
    pub fb_seq: usize,
}

pub(super) struct GuiHarness {
    pub screenshot_dir: PathBuf,
    queue: VecDeque<ScriptStep>,
    pending_events: VecDeque<Event>,
    waiting_until: Option<Instant>,
    waiting_screenshot: Option<String>,
    metrics: Vec<FrameMetrics>,
    pub cur_metrics: FrameMetrics,
    frame_idx: usize,
    pub last_screen_rect: Option<Rect>,
    pub done: bool,
    started_at: Instant,
}

impl GuiHarness {
    pub fn from_options(script_path: Option<&Path>, screenshot_dir: Option<&Path>) -> anyhow::Result<Option<Self>> {
        let Some(dir) = screenshot_dir.map(PathBuf::from) else {
            return Ok(None);
        };
        fs::create_dir_all(&dir)?;
        let queue = if let Some(sp) = script_path {
            parse_script(&fs::read_to_string(sp)?)?
        } else {
            VecDeque::new()
        };
        Ok(Some(Self {
            screenshot_dir: dir,
            queue,
            pending_events: VecDeque::new(),
            waiting_until: None,
            waiting_screenshot: None,
            metrics: Vec::new(),
            cur_metrics: FrameMetrics::default(),
            frame_idx: 0,
            last_screen_rect: None,
            done: false,
            started_at: Instant::now(),
        }))
    }

    pub fn begin_frame(&mut self, steps: usize, idle_wfi: usize, fb_seq: usize) {
        self.frame_idx += 1;
        self.cur_metrics = FrameMetrics {
            frame: self.frame_idx,
            steps,
            idle_wfi,
            fb_seq,
            ..Default::default()
        };
    }

    pub fn end_frame(&mut self, wall_ms: f32) {
        self.cur_metrics.wall_ms = wall_ms;
        self.metrics.push(self.cur_metrics.clone());
    }

    pub fn queue_raw_events(&mut self, raw: &mut egui::RawInput) {
        while let Some(ev) = self.pending_events.pop_front() {
            raw.events.push(ev);
        }
    }

    pub fn handle_screenshot_events(&mut self, ctx: &egui::Context) -> bool {
        let mut saved = false;
        let imgs: Vec<_> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
                .collect()
        });
        if let Some(img) = imgs.into_iter().last() {
            if let Some(name) = self.waiting_screenshot.take() {
                let path = self.screenshot_dir.join(&name);
                let [w, h] = img.size;
                let mut rgba = Vec::with_capacity(w * h * 4);
                for px in &img.pixels {
                    rgba.extend_from_slice(&px.to_array());
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    if let Err(e) = buf.save(&path) {
                        eprintln!("[gui-harness] failed to save {}: {e}", path.display());
                    } else {
                        println!("[gui-harness] saved {} ({w}x{h})", path.display());
                        saved = true;
                    }
                }
            }
        }
        saved
    }

    pub fn write_metrics_and_summary(&self) {
        let path = self.screenshot_dir.join("metrics.jsonl");
        if let Ok(mut f) = File::create(&path) {
            for m in &self.metrics {
                let _ = writeln!(
                    f,
                    "{{\"frame\":{},\"wall_ms\":{:.2},\"step_ms\":{:.2},\"vsync_ms\":{:.2},\"rtc_ms\":{:.2},\"fb_ms\":{:.2},\"touch_ms\":{:.2},\"steps\":{},\"idle_wfi\":{},\"fb_seq\":{}}}",
                    m.frame, m.wall_ms, m.step_ms, m.vsync_ms, m.rtc_ms, m.fb_ms, m.touch_ms, m.steps, m.idle_wfi, m.fb_seq
                );
            }
        }
        if self.metrics.is_empty() {
            return;
        }
        let stats = |sel: fn(&FrameMetrics) -> f32| -> (f32, f32, f32) {
            let mut vals: Vec<f32> = self.metrics.iter().map(sel).collect();
            vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let avg = vals.iter().sum::<f32>() / vals.len() as f32;
            let p95 = vals[((vals.len() - 1) * 95) / 100];
            let max = *vals.last().unwrap_or(&0.0);
            (avg, p95, max)
        };
        let (w_avg, w_p95, w_max) = stats(|m| m.wall_ms);
        let (s_avg, _, s_max) = stats(|m| m.step_ms);
        let (v_avg, _, v_max) = stats(|m| m.vsync_ms);
        let (fb_avg, _, fb_max) = stats(|m| m.fb_ms);
        let (t_avg, _, t_max) = stats(|m| m.touch_ms);
        println!(
            "[gui-harness] frames={} elapsed={:.1}s | wall avg={w_avg:.1}ms p95={w_p95:.1}ms max={w_max:.1}ms | step avg={s_avg:.1}/max={s_max:.1} | vsync avg={v_avg:.1}/max={v_max:.1} | touch avg={t_avg:.1}/max={t_max:.1} | fb avg={fb_avg:.1}/max={fb_max:.1}",
            self.metrics.len(),
            self.started_at.elapsed().as_secs_f32()
        );
    }

    fn watch_to_screen(&self, wx: f32, wy: f32) -> Option<Pos2> {
        let rect = self.last_screen_rect?;
        let sx = rect.min.x + (wx / 466.0) * rect.width();
        let sy = rect.min.y + (wy / 466.0) * rect.height();
        Some(Pos2::new(sx, sy))
    }
}

impl KronoEmuApp {
    pub(super) fn tick_harness(&mut self, ctx: &egui::Context) {
        let ready = self.worker.snap.boot_stage == BootStage::DisplayReady;
        let fb_frame = self.worker.snap.fb_seq;
        let total_steps = self.worker.snap.total_steps;
        let stopped = self.worker.snap.stop_reason.is_some();
        let Some(h) = self.harness.as_mut() else {
            return;
        };
        if h.done {
            return;
        }
        h.handle_screenshot_events(ctx);
        if h.waiting_screenshot.is_some() {
            ctx.request_repaint();
            return;
        }
        if let Some(deadline) = h.waiting_until {
            if Instant::now() < deadline {
                ctx.request_repaint_after(Duration::from_millis(16));
                return;
            }
            h.waiting_until = None;
        }
        if !h.pending_events.is_empty() {
            ctx.request_repaint();
            return;
        }
        let Some(step) = h.queue.pop_front() else {
            return;
        };
        match step {
            ScriptStep::WaitReady => {
                let done_boot = ready && (!self.prefer_real_fb || fb_frame >= 8 || total_steps >= 200_000_000);
                if !done_boot && !stopped {
                    h.queue.push_front(ScriptStep::WaitReady);
                    ctx.request_repaint();
                } else {
                    h.waiting_until = Some(Instant::now() + Duration::from_millis(300));
                    ctx.request_repaint();
                }
            }
            ScriptStep::WaitMs(ms) => {
                h.waiting_until = Some(Instant::now() + Duration::from_millis(ms));
                ctx.request_repaint();
            }
            ScriptStep::Move(wx, wy) => {
                if let Some(pos) = h.watch_to_screen(wx, wy) {
                    h.pending_events.push_back(Event::PointerMoved(pos));
                }
                ctx.request_repaint();
            }
            ScriptStep::Down(wx, wy) => {
                if let Some(pos) = h.watch_to_screen(wx, wy) {
                    h.pending_events.push_back(Event::PointerMoved(pos));
                    h.pending_events.push_back(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                ctx.request_repaint();
            }
            ScriptStep::Up(wx, wy) => {
                if let Some(pos) = h.watch_to_screen(wx, wy) {
                    h.pending_events.push_back(Event::PointerMoved(pos));
                    h.pending_events.push_back(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                ctx.request_repaint();
            }
            ScriptStep::Tap(wx, wy) => {
                h.queue.push_front(ScriptStep::WaitMs(120));
                h.queue.push_front(ScriptStep::Up(wx, wy));
                h.queue.push_front(ScriptStep::WaitMs(60));
                h.queue.push_front(ScriptStep::Down(wx, wy));
                ctx.request_repaint();
            }
            ScriptStep::Swipe {
                x0,
                y0,
                x1,
                y1,
                steps,
            } => {
                let n = steps.max(2);
                h.queue.push_front(ScriptStep::WaitMs(120));
                h.queue.push_front(ScriptStep::Up(x1, y1));
                for i in (1..=n).rev() {
                    let t = i as f32 / n as f32;
                    let x = x0 + (x1 - x0) * t;
                    let y = y0 + (y1 - y0) * t;
                    h.queue.push_front(ScriptStep::WaitMs(20));
                    h.queue.push_front(ScriptStep::Move(x, y));
                }
                h.queue.push_front(ScriptStep::WaitMs(20));
                h.queue.push_front(ScriptStep::Down(x0, y0));
                ctx.request_repaint();
            }
            ScriptStep::Pair => {
                println!("[gui-harness] simulate_pair");
                self.worker.send(EmuCmd::SimulatePair);
                ctx.request_repaint();
            }
            ScriptStep::Key(ev) => {
                println!("[gui-harness] key 0x{ev:08x}");
                if ev == 2 {
                    self.worker.send(EmuCmd::SideButton);
                } else {
                    self.worker.send(EmuCmd::CrownButton);
                }
                ctx.request_repaint();
            }
            ScriptStep::Scroll(diff) => {
                println!("[gui-harness] scroll {diff}");
                self.watch_os.crown_angle += diff as f32 * 0.06;
                self.worker.send(EmuCmd::Crown {
                    diff,
                    pressed: diff != 0,
                });
                ctx.request_repaint();
            }
            ScriptStep::Tab(tab) => {
                self.active_tab = tab;
                h.waiting_until = Some(Instant::now() + Duration::from_millis(80));
                ctx.request_repaint();
            }
            ScriptStep::Screenshot(name) => {
                h.waiting_screenshot = Some(name);
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
                ctx.request_repaint();
            }
            ScriptStep::Quit => {
                h.write_metrics_and_summary();
                h.done = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

fn parse_script(src: &str) -> anyhow::Result<VecDeque<ScriptStep>> {
    let mut out = VecDeque::new();
    for raw_line in src.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let step = match parts[0] {
            "wait_ready" => ScriptStep::WaitReady,
            "wait_ms" => ScriptStep::WaitMs(parts.get(1).ok_or_else(|| anyhow::anyhow!("wait_ms needs ms"))?.parse()?),
            "tap" => ScriptStep::Tap(
                parts.get(1).ok_or_else(|| anyhow::anyhow!("tap x y"))?.parse()?,
                parts.get(2).ok_or_else(|| anyhow::anyhow!("tap x y"))?.parse()?,
            ),
            "swipe" => ScriptStep::Swipe {
                x0: parts.get(1).ok_or_else(|| anyhow::anyhow!("swipe x0 y0 x1 y1 steps"))?.parse()?,
                y0: parts.get(2).ok_or_else(|| anyhow::anyhow!("swipe x0 y0 x1 y1 steps"))?.parse()?,
                x1: parts.get(3).ok_or_else(|| anyhow::anyhow!("swipe x0 y0 x1 y1 steps"))?.parse()?,
                y1: parts.get(4).ok_or_else(|| anyhow::anyhow!("swipe x0 y0 x1 y1 steps"))?.parse()?,
                steps: parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(8),
            },
            "pair" => ScriptStep::Pair,
            "key" => {
                let raw = parts.get(1).ok_or_else(|| anyhow::anyhow!("key <hex_or_dec>"))?;
                let val = if let Some(h) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
                    u32::from_str_radix(h, 16)?
                } else {
                    raw.parse()?
                };
                ScriptStep::Key(val)
            }
            "scroll" => ScriptStep::Scroll(
                parts.get(1).ok_or_else(|| anyhow::anyhow!("scroll <diff>"))?.parse()?,
            ),
            "tab" => match parts.get(1).copied().unwrap_or("") {
                "bootloader" => ScriptStep::Tab(RightTab::BootloaderFlash),
                "cpu" => ScriptStep::Tab(RightTab::CpuMmio),
                "console" => ScriptStep::Tab(RightTab::BootConsole),
                other => anyhow::bail!("unknown tab: {other}"),
            },
            "screenshot" => ScriptStep::Screenshot(
                parts.get(1).ok_or_else(|| anyhow::anyhow!("screenshot <file.png>"))?.to_string(),
            ),
            "quit" => ScriptStep::Quit,
            other => anyhow::bail!("unknown script command: {other}"),
        };
        out.push_back(step);
    }
    Ok(out)
}
