# `krono-os` v0.4.0

Clean-room `#![no_std]` Rust watch OS targeting the **Zeblaze Btalk 3 GPS (`ATS3085S`)** memory map inside `krono-emu`. Uses **zero assets from real firmware dumps** (original `5×7` bitmap font, single-pass SDF anti-aliased graphics, Q12 animation engine, and direct MMIO drivers).

## Quick Start (One Command)
```bash
# Launch interactive desktop GUI
./scripts/run_os.sh

# Run full automated regression gate (build -> pack -> verify -> WFI soak -> touch/button/crown EmuWorker tests)
./scripts/run_os.sh --test

# Headless smoke test + capture 466x466 PNG
./scripts/run_os.sh --dump /tmp/opencode/krono_os.png

# Attach GDB RSP debugger (`target remote 127.0.0.1:12349`)
./scripts/run_os.sh --gdb 12349

# Compile pure-Rust AOT module (.so)
./scripts/run_os.sh --recomp
```

## What's Included in v0.4.0
- **Interactive Input (Unified `Gpio_Handler` on `IRQ 36` & `IRQ 37`)**:
  - **Touchscreen (`CST816T` over `I2C_0` + `GPIOB` pin 31)**: clean tap-on-release and **live horizontal drag-following** between screens (`|dx| >= 55` completes slide, `< 55` snaps back).
  - **Crown Button (`GPIOA` pin 10)**: Watchface → Sensors; any other screen → Home (Watchface).
  - **Side Button (`GPIOA` pin 11)**: jumps straight to Stopwatch (or toggles `START`/`PAUSE` when already on Stopwatch).
  - **Crown Scroll (`GPIOB` pin 29)**: cycles screens smoothly with animated slide (or adjusts brightness in Settings).
- **`src/anim.rs`**: Q12 (`0..=4096`) fixed-point easing (`ease_out_cubic`, `ease_in_out_quad`, `ease_out_back`), `Tween` (`value` + `value_spring`), chord-span single-pass **anti-aliased `draw_arc_deg_aa`** with rounded endcaps, and `u32`-aligned horizontal slide compositor (`blit_slide_horizontal`).
- **`src/hal.rs`**: clean-room drivers for `RTC`, `PMUADC` battery %, `I2C_0` `CST816T`, `I2C_1` `HX3918` HR/SpO2 & `LIS2DH12`, `UART_1` GNSS `$GPGGA`, `GPIO` buttons/touch/crown, `PWM` backlight/motor, **`DAC_0` UI click chirp**, virtual BT mailbox status, `WDT`, `DE_FILL`, `SDMA2`, and SDF anti-aliased primitives (`fill_circle_aa`, `fill_round_rect_aa`, `draw_ring_aa`).
- **`src/ui.rs` & `src/main.rs`**: 4 anti-aliased animated screens:
  1. **Watchface**: AA emerald seconds progress arc + track, inset cyan `PMUADC` battery arc, cardinal dots, live `HH:MM:SS` / `YYYY-MM-DD`, BT/T/B/BAT pill, `SETTINGS`.
  2. **Sensors**: AA `SpO2` progress ring, glowing pulsing heart dot, live `HR` bpm, `SpO2 %`, and `$GPGGA` GPS fix status.
  3. **Stopwatch**: `MM:SS.D` driven by `TIMER0` with AA sweeping arc, `START`/`PAUSE`, `RESET`.
  4. **Settings**: spring-tweened brightness slider with white circular thumb (`PWM0`), `VIB ON/OFF` (`PWM1`), **`SND ON/OFF`** (`DAC_0`), `BACK`.
