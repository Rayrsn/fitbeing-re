mod cpu;
mod flash;
mod mmio;
mod ota;
mod recomp;
mod rom;
mod ui;
mod watch_os;
mod watchface;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use flash::VirtualFlash;
use ota::OtaImage;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "krono-emu", about = "Virtual ATS3085S bootloader & Cortex-M4F firmware harness")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run Phase 1 virtual bootloader checks (magic, IEEE CRC-32, dev_id, vector table, A/B staging)
    Verify {
        /// Path to .ota firmware image
        ota: PathBuf,
    },
    /// Run Phase 2 virtual bootloader handoff into Unicorn ARM Cortex-M4F
    Boot {
        /// Path to .ota firmware image
        ota: PathBuf,
        /// Maximum instructions to execute before stopping
        #[arg(long, default_value_t = 50_000)]
        max_steps: usize,
        /// Optional path to save the final 466x466 RGB565 framebuffer as PNG
        #[arg(long)]
        dump_fb: Option<PathBuf>,
        /// Simulate a paired watch so launcher skips first-boot Language OOBE and opens dial_ui (view 59)
        #[arg(long, default_value_t = false)]
        skip_oobe: bool,
    },
    /// Execute a single Thumb-2 function in isolation with synthetic registers & SRAM
    Call {
        /// Path to .ota firmware image
        ota: PathBuf,
        /// Target function address in Flash (hex like 0x10001069 or decimal)
        #[arg(long)]
        addr: String,
        /// Comma-separated R0..R3 integer arguments (e.g. 0,1)
        #[arg(long, default_value = "")]
        args: String,
        /// Maximum instructions to execute
        #[arg(long, default_value_t = 10_000)]
        max_steps: usize,
    },
    /// Launch the native desktop GUI showing the virtual watch booting
    Ui {
        /// Path to .ota firmware image
        ota: PathBuf,
        /// Optional path to a watch face directory (defaults to stock Dynamic 1 / bymm_1023_03)
        #[arg(long)]
        face: Option<PathBuf>,
        /// Simulate a paired watch so launcher skips first-boot OOBE and opens dial_ui (view 59)
        #[arg(long, default_value_t = false)]
        skip_oobe: bool,
        /// Optional path to a scripted GUI test sequence (wait_ready, tap, swipe, pair, tab, screenshot, quit)
        #[arg(long)]
        script: Option<PathBuf>,
        /// Directory to save GUI screenshots and frame-time metrics (metrics.jsonl)
        #[arg(long)]
        screenshot_dir: Option<PathBuf>,
    },
}

fn parse_u64(s: &str) -> Result<u64> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        Ok(u64::from_str_radix(hex, 16)?)
    } else {
        Ok(trimmed.parse()?)
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Verify { ota: path } => {
            let img = OtaImage::from_file(&path)?;
            println!("=== krono-emu Phase 1 Bootloader Verification ===");
            println!("  File: {} ({} bytes)", path.display(), img.raw.len());
            let (ok, checks) = img.verify();
            for (name, passed, detail) in &checks {
                let tag = if *passed { "PASS" } else { "FAIL" };
                println!("  [{tag}] {name:22} {detail}");
            }
            let mut flash = VirtualFlash::default_btalk3_gps();
            match flash.stage_ota(&img) {
                Ok(slot) => {
                    println!("  [PASS] {:22} staged to {:?} (active={:?})", "Virtual A/B flash", slot, flash.active_slot);
                }
                Err(e) => {
                    println!("  [FAIL] {:22} {e}", "Virtual A/B flash");
                    bail!("bootloader verification failed");
                }
            }
            if !ok {
                bail!("one or more OTA checks failed");
            }
            println!("Result: ALL CHECKS PASSED");
        }
        Commands::Boot {
            ota: path,
            max_steps,
            dump_fb,
            skip_oobe,
        } => {
            let img = OtaImage::from_file(&path)?;
            let (ok, _) = img.verify();
            if !ok {
                bail!("refusing to boot invalid OTA image (run `krono-emu verify` for details)");
            }
            println!("=== krono-emu Phase 2 Cortex-M4F Virtual Boot ===");
            println!(
                "  Handing off to Reset_Handler @ 0x{:08x} (SP=0x{:08x}, max_steps={max_steps}, skip_oobe={skip_oobe})",
                img.vectors.reset_handler, img.vectors.initial_sp
            );
            let (report, fb_rgba) =
                cpu::run_boot_with_fb(&img, max_steps, dump_fb.is_some(), skip_oobe)?;
            cpu::print_report(&report);
            if let Some(out_path) = dump_fb {
                if let Some(rgba) = fb_rgba {
                    let img_buf: image::RgbaImage = image::RgbaImage::from_raw(466, 466, rgba)
                        .ok_or_else(|| anyhow::anyhow!("invalid 466x466 RGBA buffer"))?;
                    img_buf.save(&out_path)?;
                    println!("  Saved framebuffer PNG: {}", out_path.display());
                } else {
                    println!("  No non-empty framebuffer captured.");
                }
            }
        }
        Commands::Call {
            ota: path,
            addr,
            args,
            max_steps,
        } => {
            let img = OtaImage::from_file(&path)?;
            let addr_val = parse_u64(&addr)?;
            let parsed_args: Vec<u32> = if args.trim().is_empty() {
                vec![]
            } else {
                args.split(',')
                    .map(|s| parse_u64(s).map(|v| v as u32))
                    .collect::<Result<Vec<_>>>()?
            };
            println!("=== krono-emu Isolated Function Call ===");
            println!("  Target: 0x{addr_val:08x}, args={parsed_args:?}, max_steps={max_steps}");
            let report = cpu::run_function(&img, addr_val, &parsed_args, max_steps)?;
            cpu::print_report(&report);
        }
        Commands::Ui {
            ota: path,
            face,
            skip_oobe,
            script,
            screenshot_dir,
        } => {
            ui::launch_ui(path, face, skip_oobe, script, screenshot_dir)?;
        }
    }
    Ok(())
}
