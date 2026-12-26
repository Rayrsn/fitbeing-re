mod ble_bridge;
mod cpu;
mod flash;
mod gdb;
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
        /// Optional flat 16 MiB SPI NOR image for persistent read/write storage
        #[arg(long)]
        nor: Option<PathBuf>,
        /// Optional local TCP port for GDB RSP debugging (`target remote 127.0.0.1:<port>`)
        #[arg(long)]
        gdb: Option<u16>,
        /// Optional path to export captured `DAC_0` PCM16 audio as a stereo RIFF/WAVE file
        #[arg(long)]
        audio_wav: Option<PathBuf>,
        /// Sample rate in Hz for `--audio-wav`
        #[arg(long, default_value_t = 16_000)]
        audio_rate: u32,
        /// Attempt live host playback of captured `DAC_0` PCM16 audio via `pw-cat`/`paplay`/`aplay`
        #[arg(long)]
        play_audio: bool,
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
    /// Inspect all 16 MiB SPI NOR flash partitions from a dumped `captures/` dir or flat `.img`
    FlashInspect {
        /// Optional path to a flat 16 MiB NOR image (defaults to assembling `captures/`)
        image: Option<PathBuf>,
        /// Optional path to an OTA image to overlay onto `fw0_sys`
        #[arg(long)]
        ota: Option<PathBuf>,
        /// Path to captures directory containing `part_*.bin` dumps
        #[arg(long, default_value = "captures")]
        captures: PathBuf,
    },
    /// Pack a raw Cortex-M4F XIP binary (vector table at +0x0200) into an Actions `.ota` image
    PackOta {
        /// Input raw XIP binary
        input: PathBuf,
        /// Output `.ota` file
        output: PathBuf,
        /// Entry name in the outer OTA header
        #[arg(long, default_value = "zephyr.bin")]
        name: String,
        /// Hardware device ID (4058 = Zeblaze Btalk 3 GPS)
        #[arg(long, default_value_t = ota::EXPECTED_DEV_ID)]
        dev_id: u32,
    },
    /// Assemble a full 16 MiB SPI NOR flash image from `captures/` and an optional `.ota` overlay
    PackNor {
        /// Output 16 MiB `.img` file
        output: PathBuf,
        /// Optional `.ota` image to overlay into `fw0_sys` (`0x0002_4000`)
        #[arg(long)]
        ota: Option<PathBuf>,
        /// Captures directory containing `part_*.bin` dumps
        #[arg(long, default_value = "captures")]
        captures: PathBuf,
    },
    /// Generate and compile a pure-Rust AOT module (`krono_recomp`) for any OTA or custom OS image
    Recomp {
        /// Path to `.ota` firmware or custom OS image
        ota: PathBuf,
        /// Comma-separated entry PCs in Flash (defaults to Reset_Handler from vector table)
        #[arg(long, default_value = "")]
        entries: String,
        /// Output name (written under `/tmp/opencode/<name>.so` and `.rs`)
        #[arg(long, default_value = "libkrono_aot_custom")]
        name: String,
    },
    /// Extract a named ACPT partition (or index) from a 16 MiB SPI NOR image
    FlashExtract {
        /// Input 16 MiB NOR image
        image: PathBuf,
        /// ACPT partition name (e.g. `res_a`, `nvram_us`, `fw0_rec`) or numeric index
        part: String,
        /// Output binary path
        output: PathBuf,
    },
    /// Replace a named ACPT partition in a 16 MiB SPI NOR image (size-checked)
    FlashReplace {
        /// 16 MiB NOR image to update in place (or `--output`)
        image: PathBuf,
        /// ACPT partition name (e.g. `res_a`, `nvram_us`, `fw0_sys`) or numeric index
        part: String,
        /// Replacement binary (padded with `0xff` if smaller than partition size)
        input: PathBuf,
        /// Optional separate output image path
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// List files inside an Actions `sdfs.bin` partition dump (`fw0_sdfs`, `sdfs_k`, etc.)
    SdfsLs {
        /// Path to the SDFS partition binary
        path: PathBuf,
    },
    /// Extract all files from an Actions `sdfs.bin` partition dump into a directory
    SdfsExtract {
        /// Path to the SDFS partition binary
        path: PathBuf,
        /// Output directory
        out_dir: PathBuf,
    },
    /// Pack all regular files inside a directory into an Actions `sdfs.bin` partition image
    SdfsPack {
        /// Input directory containing files to pack (names truncated to 11 ASCII chars)
        in_dir: PathBuf,
        /// Output SDFS binary path
        output: PathBuf,
    },
    /// List files inside an Actions `PTFS` (`udisk`) partition dump
    PtfsLs {
        /// Path to the `udisk` / PTFS partition binary
        path: PathBuf,
    },
    /// Extract all files from an Actions `PTFS` (`udisk`) partition dump into a directory
    PtfsExtract {
        /// Path to the `udisk` / PTFS partition binary
        path: PathBuf,
        /// Output directory
        out_dir: PathBuf,
    },
    /// Pack all files inside a directory (recursively) into an Actions `PTFS` (`udisk`) image
    PtfsPack {
        /// Input directory
        in_dir: PathBuf,
        /// Output PTFS binary path
        output: PathBuf,
        /// Minimum image size in bytes (defaults to 3 MiB = `udisk` slot size)
        #[arg(long, default_value_t = 0x30_0000)]
        size: usize,
    },
    /// List all key-value records inside an Actions `NVSR` NVRAM dump (`nvram_fa1`/`fa2`/`us`)
    NvramLs {
        /// Path to the NVRAM partition binary
        path: PathBuf,
    },
    /// Set (or add) a key=value entry inside an Actions `NVSR` NVRAM image with exact CRC-8 & hash
    NvramSet {
        /// Input NVRAM partition binary
        path: PathBuf,
        /// Key name (e.g. `BIND_STATUS` or `TONE_VOLUME`)
        key: String,
        /// Value string (use `--nul` for NUL-terminated string values like `TONE_VOLUME`)
        value: String,
        /// Append trailing NUL byte to value
        #[arg(long, default_value_t = false)]
        nul: bool,
        /// Optional output path (defaults to overwriting `path`)
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Start a local virtual Creek BLE TCP server for `tui/` or `scripts/creek_ble.py` testing
    BleServe {
        /// TCP port on `127.0.0.1`
        #[arg(long, default_value_t = 12350)]
        port: u16,
        /// Optional maximum number of client connections before exiting
        #[arg(long)]
        max_clients: Option<usize>,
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
        /// Optional flat 16 MiB SPI NOR image for persistent read/write storage
        #[arg(long)]
        nor: Option<PathBuf>,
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
            nor,
            gdb,
            audio_wav,
            audio_rate,
            play_audio,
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
            let wav_opt = audio_wav.as_deref().map(|p| (p, audio_rate));
            let (report, fb_rgba) = cpu::run_boot_with_audio(
                &img,
                max_steps,
                dump_fb.is_some(),
                skip_oobe,
                nor.as_deref(),
                gdb,
                wav_opt,
                play_audio,
                audio_rate,
            )?;
            cpu::print_report(&report);
            if let Some(wav_path) = audio_wav {
                if wav_path.exists() {
                    println!("  Saved DAC_0 audio WAV ({audio_rate} Hz): {}", wav_path.display());
                } else {
                    println!("  No DAC_0 PCM audio samples captured.");
                }
            }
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
        Commands::FlashInspect { image, ota, captures } => {
            let nor = if let Some(img_path) = image {
                flash::NorFlashImage::from_image_file(&img_path)
                    .ok_or_else(|| anyhow::anyhow!("failed to read NOR image {}", img_path.display()))?
            } else if let Some(ota_path) = ota {
                let ota_img = OtaImage::from_file(&ota_path)?;
                flash::NorFlashImage::from_captures_dir(&captures, &ota_img)
                    .ok_or_else(|| anyhow::anyhow!("missing captures/part_2_fw0_para.bin in {}", captures.display()))?
            } else {
                // Load raw captures directly without modifying fw0_sys.
                let para = std::fs::read(captures.join("part_2_fw0_para.bin"))?;
                let mut data = vec![0xffu8; flash::NOR_FLASH_SIZE];
                data[0x1000..0x1000 + para.len().min(0x1000)].copy_from_slice(&para[..para.len().min(0x1000)]);
                let mut loaded = Vec::new();
                for (name, off, fname) in [
                    ("fw0_boot", 0x0000_0000u32, "part_1_fw0_boot.bin"),
                    ("fw0_para", 0x0000_1000u32, "part_2_fw0_para.bin"),
                    ("fw0_rec", 0x0000_4000, "part_3_fw0_rec.bin"),
                    ("fw0_sys", 0x0002_4000, "part_4_fw0_sys.bin"),
                    ("fw0_sdfs", 0x0023_4000, "part_5_fw0_sdfs.bin"),
                    ("nvram_fa1", 0x0023_e000, "part_6_nvram_fa1.bin"),
                    ("nvram_fa2", 0x0023_f000, "part_7_nvram_fa2.bin"),
                    ("nvram_us", 0x0024_1000, "part_8_nvram_us.bin"),
                    ("sdfs_k", 0x0024_3000, "part_20_sdfs_k.bin"),
                    ("res_a", 0x002c_3000, "part_10_res_a.bin"),
                    ("res_ext", 0x0055_0000, "part_11_res_ext.bin"),
                    ("font", 0x0058_0000, "part_12_font.bin"),
                    ("udisk", 0x0084_0000, "part_40_udisk.bin"),
                    ("user", 0x00b4_0000, "part_42_user.bin"),
                ] {
                    if let Ok(b) = std::fs::read(captures.join(fname)) {
                        let s = off as usize;
                        let e = (s + b.len()).min(data.len());
                        data[s..e].copy_from_slice(&b[..e - s]);
                        loaded.push((name, off, e - s));
                    }
                }
                flash::NorFlashImage { data, loaded_parts: loaded }
            };
            let entries = nor.parse_acpt_table();
            println!("=== krono-emu 16 MiB SPI NOR Partition Map ({} ACPT entries) ===", entries.len());
            println!("  {:>2}  {:<10} {:>10} {:>10} {:>8} {:>6}  {}", "#", "Name", "Offset", "End", "Size", "Used%", "CRC-32");
            let mut cursor = 0u32;
            let mut gap_count = 0usize;
            for (i, e) in entries.iter().enumerate() {
                if e.offset > cursor {
                    println!("      [GAP]      0x{:08x} 0x{:08x} {:>7}K", cursor, e.offset, (e.offset - cursor) / 1024);
                    gap_count += 1;
                }
                let s = e.offset as usize;
                let end = (s + e.size as usize).min(nor.data.len());
                let slice = &nor.data[s..end];
                let used = slice.iter().filter(|&&b| b != 0xff).count();
                let pct = if slice.is_empty() { 0.0 } else { used as f64 / slice.len() as f64 * 100.0 };
                let crc = crc32fast::hash(slice);
                println!(
                    "  {:>2}  {:<10} 0x{:08x} 0x{:08x} {:>7}K {:>5.1}%  0x{:08x}",
                    i, e.name, e.offset, e.offset + e.size, e.size / 1024, pct, crc
                );
                cursor = cursor.max(e.offset + e.size);
            }
            println!("  Coverage: 0x00000000..0x{:08x} ({:.1} MiB, {} gaps)", cursor, cursor as f64 / (1024.0 * 1024.0), gap_count);
            if let Some(mbrec) = flash::parse_mbrec_header(&nor.data[..0x1000.min(nor.data.len())]) {
                println!(
                    "  Bootloader (mbrec): name={} chip={} load=0x{:08x} entry=0x{:08x} size={}B hdr={}B ver=0x{:08x}",
                    mbrec.name, mbrec.chip_tag, mbrec.load_addr, mbrec.entry_addr, mbrec.payload_size, mbrec.hdr_size, mbrec.version
                );
            }
        }
        Commands::PackOta { input, output, name, dev_id } => {
            let xip = std::fs::read(&input)?;
            let ota_bytes = OtaImage::pack_xip(&xip, &name, dev_id)?;
            let parsed = OtaImage::parse(ota_bytes.clone())?;
            let (ok, checks) = parsed.verify();
            if !ok {
                let bad: Vec<_> = checks.into_iter().filter(|(_, p, _)| !p).map(|(n, _, d)| format!("{n}: {d}")).collect();
                bail!("packed OTA failed self-verification: {}", bad.join("; "));
            }
            std::fs::write(&output, &ota_bytes)?;
            println!("Packed {} ({} bytes, CRC-32=0x{:08x}, dev_id={dev_id}) -> {}", input.display(), ota_bytes.len(), parsed.header_crc, output.display());
        }
        Commands::PackNor { output, ota, captures } => {
            let mut data = vec![0xffu8; flash::NOR_FLASH_SIZE];
            let mut loaded = Vec::new();
            for (name, off, fname) in [
                ("fw0_boot", 0x0000_0000u32, "part_1_fw0_boot.bin"),
                ("fw0_para", 0x0000_1000u32, "part_2_fw0_para.bin"),
                ("fw0_rec", 0x0000_4000, "part_3_fw0_rec.bin"),
                ("fw0_sys", 0x0002_4000, "part_4_fw0_sys.bin"),
                ("fw0_sdfs", 0x0023_4000, "part_5_fw0_sdfs.bin"),
                ("nvram_fa1", 0x0023_e000, "part_6_nvram_fa1.bin"),
                ("nvram_fa2", 0x0023_f000, "part_7_nvram_fa2.bin"),
                ("nvram_us", 0x0024_1000, "part_8_nvram_us.bin"),
                ("sdfs_k", 0x0024_3000, "part_20_sdfs_k.bin"),
                ("res_a", 0x002c_3000, "part_10_res_a.bin"),
                ("res_ext", 0x0055_0000, "part_11_res_ext.bin"),
                ("font", 0x0058_0000, "part_12_font.bin"),
                ("udisk", 0x0084_0000, "part_40_udisk.bin"),
                ("user", 0x00b4_0000, "part_42_user.bin"),
            ] {
                if let Ok(b) = std::fs::read(captures.join(fname)) {
                    let s = off as usize;
                    let e = (s + b.len()).min(data.len());
                    data[s..e].copy_from_slice(&b[..e - s]);
                    loaded.push((name, off, e - s));
                }
            }
            if let Some(ota_path) = ota {
                let img = OtaImage::from_file(&ota_path)?;
                let xip = img.zephyr_xip_bytes();
                let s = flash::NOR_FW0_SYS_OFFSET as usize;
                let e = (s + xip.len().min(0x0021_0000)).min(data.len());
                data[s..e].copy_from_slice(&xip[..e - s]);
                loaded.push(("fw0_sys(ota)", flash::NOR_FW0_SYS_OFFSET, e - s));
            }
            let nor = flash::NorFlashImage { data, loaded_parts: loaded };
            nor.save_to_file(&output)?;
            println!("Assembled 16 MiB NOR image ({} partitions) -> {}", nor.loaded_parts.len(), output.display());
        }
        Commands::Recomp { ota: path, entries, name } => {
            let img = OtaImage::from_file(&path)?;
            let xip = img.zephyr_xip_bytes();
            let entry_pcs: Vec<u32> = if entries.trim().is_empty() {
                vec![img.vectors.reset_handler & !1]
            } else {
                entries
                    .split(',')
                    .map(|s| parse_u64(s).map(|v| (v as u32) & !1))
                    .collect::<Result<Vec<_>>>()?
            };
            let t0 = std::time::Instant::now();
            let hooks = std::collections::BTreeSet::new();
            let end = (ota::FLASH_BASE as usize + xip.len()).min(ota::FLASH_BASE as usize + 0x001c_0000) as u32;
            let aot = recomp::runtime::AotEngine::build_multi_cached(
                &[(ota::FLASH_BASE as u32, end, xip)],
                &entry_pcs,
                &hooks,
                0x103f_fffe,
                &name,
                Some(&name),
            )
            .ok_or_else(|| anyhow::anyhow!("failed to compile AOT module for {}", path.display()))?;
            println!(
                "Built pure-Rust AOT module /tmp/opencode/{name}.so ({} funcs / {} insns) in {:.2}s",
                aot.lifted_funcs,
                aot.lifted_insns,
                t0.elapsed().as_secs_f64()
            );
        }
        Commands::FlashExtract { image, part, output } => {
            let nor = flash::NorFlashImage::from_image_file(&image)
                .ok_or_else(|| anyhow::anyhow!("failed to read NOR image {}", image.display()))?;
            let entries = nor.parse_acpt_table();
            let entry = if let Ok(idx) = part.parse::<usize>() {
                entries.get(idx)
            } else {
                entries.iter().find(|e| e.name == part)
            }
            .ok_or_else(|| anyhow::anyhow!("ACPT partition '{part}' not found"))?;
            let s = entry.offset as usize;
            let e = (s + entry.size as usize).min(nor.data.len());
            std::fs::write(&output, &nor.data[s..e])?;
            println!(
                "Extracted {} (0x{:08x}..0x{:08x}, {} B, CRC-32=0x{:08x}) -> {}",
                entry.name,
                entry.offset,
                entry.offset + entry.size,
                e - s,
                crc32fast::hash(&nor.data[s..e]),
                output.display()
            );
        }
        Commands::FlashReplace { image, part, input, output } => {
            let mut nor = flash::NorFlashImage::from_image_file(&image)
                .ok_or_else(|| anyhow::anyhow!("failed to read NOR image {}", image.display()))?;
            let entries = nor.parse_acpt_table();
            let entry = if let Ok(idx) = part.parse::<usize>() {
                entries.get(idx).cloned()
            } else {
                entries.iter().find(|e| e.name == part).cloned()
            }
            .ok_or_else(|| anyhow::anyhow!("ACPT partition '{part}' not found"))?;
            let payload = std::fs::read(&input)?;
            if payload.len() > entry.size as usize {
                bail!(
                    "replacement too large for {} ({} B > {} B)",
                    entry.name,
                    payload.len(),
                    entry.size
                );
            }
            nor.erase(entry.offset, entry.size as usize);
            nor.write(entry.offset, &payload);
            let dst = output.unwrap_or(image);
            nor.save_to_file(&dst)?;
            println!(
                "Replaced {} (0x{:08x}, {} B payload / {} B slot, CRC-32=0x{:08x}) -> {}",
                entry.name,
                entry.offset,
                payload.len(),
                entry.size,
                crc32fast::hash(&nor.data[entry.offset as usize..(entry.offset + entry.size) as usize]),
                dst.display()
            );
        }
        Commands::SdfsLs { path } => {
            let data = std::fs::read(&path)?;
            let entries = flash::parse_sdfs(&data)
                .ok_or_else(|| anyhow::anyhow!("{} is not a valid Actions sdfs.bin image", path.display()))?;
            println!("=== {} ({} files) ===", path.display(), entries.len());
            println!("  {:>2}  {:<14} {:>10} {:>8}  {}", "#", "Name", "Offset", "Size", "Checksum");
            for (i, e) in entries.iter().enumerate() {
                println!("  {:>2}  {:<14} 0x{:08x} {:>8}  0x{:08x}", i, e.name, e.offset, e.size, e.checksum);
            }
        }
        Commands::SdfsExtract { path, out_dir } => {
            let data = std::fs::read(&path)?;
            let entries = flash::parse_sdfs(&data)
                .ok_or_else(|| anyhow::anyhow!("{} is not a valid Actions sdfs.bin image", path.display()))?;
            std::fs::create_dir_all(&out_dir)?;
            let mut extracted = 0usize;
            for e in &entries {
                let s = e.offset as usize;
                let end = (s + e.size as usize).min(data.len());
                if s <= end && !e.name.contains('/') && !e.name.contains("..") {
                    std::fs::write(out_dir.join(&e.name), &data[s..end])?;
                    extracted += 1;
                }
            }
            println!("Extracted {extracted} files from {} -> {}", path.display(), out_dir.display());
        }
        Commands::SdfsPack { in_dir, output } => {
            let mut items = Vec::new();
            for ent in std::fs::read_dir(&in_dir)? {
                let ent = ent?;
                if ent.file_type()?.is_file() {
                    let name = ent.file_name().to_string_lossy().into_owned();
                    let bytes = std::fs::read(ent.path())?;
                    items.push((name, bytes));
                }
            }
            items.sort_by(|a, b| a.0.cmp(&b.0));
            let packed = flash::pack_sdfs(&items);
            std::fs::write(&output, &packed)?;
            println!(
                "Packed {} files ({} bytes) -> {}",
                items.len(),
                packed.len(),
                output.display()
            );
        }
        Commands::PtfsLs { path } => {
            let data = std::fs::read(&path)?;
            let entries = flash::parse_ptfs(&data)
                .ok_or_else(|| anyhow::anyhow!("{} is not a valid Actions PTFS image", path.display()))?;
            println!("=== {} ({} PTFS files) ===", path.display(), entries.len());
            for (i, e) in entries.iter().enumerate() {
                println!(
                    "  {:>2}  {:<28} {:>8} B  blocks={:?}",
                    i, e.name, e.size, e.blocks
                );
            }
        }
        Commands::PtfsExtract { path, out_dir } => {
            let data = std::fs::read(&path)?;
            let entries = flash::parse_ptfs(&data)
                .ok_or_else(|| anyhow::anyhow!("{} is not a valid Actions PTFS image", path.display()))?;
            std::fs::create_dir_all(&out_dir)?;
            for e in &entries {
                let bytes = flash::read_ptfs_file(&data, e);
                let safe = e.name.trim_start_matches('/').replace("..", "_");
                let dst = out_dir.join(&safe);
                if let Some(parent) = dst.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&dst, &bytes)?;
                println!("  Extracted {} ({} B) -> {}", e.name, bytes.len(), dst.display());
            }
        }
        Commands::PtfsPack { in_dir, output, size } => {
            fn collect_files(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
                for ent in std::fs::read_dir(dir)? {
                    let ent = ent?;
                    let p = ent.path();
                    if ent.file_type()?.is_dir() {
                        collect_files(root, &p, out)?;
                    } else if ent.file_type()?.is_file() {
                        let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                        let name = if rel.contains('/') { format!("/{rel}") } else { rel };
                        out.push((name, std::fs::read(&p)?));
                    }
                }
                Ok(())
            }
            let mut files = Vec::new();
            collect_files(&in_dir, &in_dir, &mut files)?;
            files.sort_by(|a, b| a.0.cmp(&b.0));
            let packed = flash::pack_ptfs(&files, size);
            std::fs::write(&output, &packed)?;
            println!("Packed {} PTFS files ({} B) -> {}", files.len(), packed.len(), output.display());
        }
        Commands::NvramLs { path } => {
            let data = std::fs::read(&path)?;
            let entries = flash::parse_nvsr(&data);
            println!("=== {} ({} NVSR entries) ===", path.display(), entries.len());
            for e in &entries {
                let preview = if e.value.iter().all(|&b| b == 0 || (0x20..=0x7e).contains(&b)) {
                    let trimmed = e.value.iter().position(|&b| b == 0).unwrap_or(e.value.len());
                    format!("\"{}\"", String::from_utf8_lossy(&e.value[..trimmed]))
                } else {
                    format!("hex({})", e.value.iter().take(16).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(""))
                };
                println!(
                    "  [sec=0x{:04x} @0x{:04x}] {:<20} ({:>3} B) = {}",
                    e.sector_offset, e.item_offset, e.key, e.value.len(), preview
                );
            }
        }
        Commands::NvramSet { path, key, value, nul, output } => {
            let data = std::fs::read(&path)?;
            let mut items: Vec<(String, Vec<u8>)> = flash::parse_nvsr(&data)
                .into_iter()
                .map(|e| (e.key, e.value))
                .collect();
            let mut val_bytes = value.into_bytes();
            if nul {
                val_bytes.push(0);
            }
            if let Some(slot) = items.iter_mut().find(|(k, _)| k == &key) {
                slot.1 = val_bytes;
            } else {
                items.push((key.clone(), val_bytes));
            }
            let seq = data.get(8).copied().unwrap_or(0).wrapping_add(1);
            let packed = flash::pack_nvsr(&items, seq, data.len());
            let dst = output.unwrap_or(path);
            std::fs::write(&dst, &packed)?;
            println!(
                "Updated NVSR key '{}' ({} total entries, seq={seq}) -> {}",
                key,
                items.len(),
                dst.display()
            );
        }
        Commands::BleServe { port, max_clients } => {
            ble_bridge::run_ble_tcp_server(port, max_clients)?;
        }
        Commands::Ui {
            ota: path,
            face,
            skip_oobe,
            script,
            screenshot_dir,
            nor,
        } => {
            ui::launch_ui(path, face, skip_oobe, nor, script, screenshot_dir)?;
        }
    }
    Ok(())
}
