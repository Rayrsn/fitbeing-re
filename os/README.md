# `krono-os` v0.7.0

Clean-room `#![no_std]` Rust watch OS targeting the **Zeblaze Btalk 3 GPS (`ATS3085S`)** memory map inside `krono-emu`. Designed with a **watchOS / Wear OS-inspired aesthetic** using **Inter v4.1 (SIL OFL 1.1)** anti-aliased typography, OLED radial ambient glows, frosted glass surfaces, 16 clean-room A4 vector icons, and **zero assets from real firmware dumps**.

## Quick Start (One Command)
```bash
# Launch interactive desktop GUI
./scripts/run_os.sh

# Run full automated regression gate (build -> pack -> verify -> WFI soak -> 3-face + EmuWorker tests)
./scripts/run_os.sh --test

# Headless smoke test + capture 466x466 PNG
./scripts/run_os.sh --dump /tmp/opencode/krono_os.png

# Attach GDB RSP debugger (`target remote 127.0.0.1:12349`)
./scripts/run_os.sh --gdb 12349

# Compile pure-Rust AOT module (.so)
./scripts/run_os.sh --recomp
```

## What's New in v0.7.0
- **Inter v4.1 Typography (`src/gfx/font_aa.rs`, `scripts/gen_font_atlas.py`)**: 6 packed A4 anti-aliased weights/sizes (`84 px Light`, `52 px SemiBold`, `40 px Medium`, `26 px SemiBold`, `19 px Medium`, `14 px Medium`) with tabular numerals — only `62.6 KiB` (`< 3%` of XIP flash).
- **OLED Glass Surface System (`src/gfx/surface.rs`)**: PSRAM-cached radial ambient glows (`0x3818_0000`), vertical-gradient frosted glass cards/circles with 1 px specular rims, multi-stop gradient progress arcs, precision 60-tick analog dial & AA hands, and **parallax horizontal transitions** (`blit_slide_parallax`).
- **16 Clean-Room A4 Vector Icons (`src/gfx/icons.rs`, `scripts/gen_icons.py`)**: Heart, Droplet, GPS arrow, Bluetooth, Bolt, Sun, Sound, Vibrate, Gear, Play, Pause, Reset, Face, Chevrons (`3.6 KiB`).
- **3 Selectable Watchfaces** (tap top-center pill or `Face` tile in Control Center):
  1. **Solar Minimal**: huge Inter Light `84 px` tabular clock, gradient seconds arc, and 3 circular glass complications (Battery ring, Heart Rate, Settings gear).
  2. **Chronograph**: 60-tick precision analog bezel, tapered AA hands with soft drop shadow, coral sweeping second hand, frosted date window.
  3. **Activity Rings**: triple nested gradient rings (HR / SpO2 / Battery) framing digital time.
- **Health (`Sensors`)**: warm crimson ambient glow, pulsing Bezier heart, `72` `BPM`, frosted `SpO2` & `GPS` glass cards, `Stopwatch >` pill.
- **Stopwatch**: 60-tick precision ring, gradient progress arc, tabular `00:00.0`, glossy circular Play/Pause & Reset buttons.
- **Control Center (`Settings`)**: full-width **scrubbable glass brightness slider** with Sun icon (drag live 20–100%), **2×2 glossy squircle quick toggles** (`Vibrate`, `Sound`, `Bluetooth`, `Solar`/`Chrono`/`Rings`), tactile press highlights, and `Done` pill.
- **Interactive Input**: unified `Gpio_Handler` on `IRQ 36` & `IRQ 37` handling touch, live drag-following, crown button, side button, and crown scroll.
