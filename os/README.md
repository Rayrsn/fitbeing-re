# `krono-os` v0.3.0

Clean-room `#![no_std]` Rust watch OS targeting the **Zeblaze Btalk 3 GPS (`ATS3085S`)** memory map inside `krono-emu`. Uses **zero assets from real firmware dumps** (original `5×7` bitmap font, vector arcs, Q12 animation engine, and drivers).

## Quick Start (One Command)
```bash
# Launch interactive desktop GUI
./scripts/run_os.sh

# Run automated non-skipping regression gate (build -> pack -> verify -> WFI soak -> touch slide test)
./scripts/run_os.sh --test

# Headless smoke test + capture 466x466 PNG
./scripts/run_os.sh --dump /tmp/opencode/krono_os.png

# Attach GDB RSP debugger (`target remote 127.0.0.1:12349`)
./scripts/run_os.sh --gdb 12349

# Compile pure-Rust AOT module (.so)
./scripts/run_os.sh --recomp
```

## What's Included in v0.3.0
- **`src/anim.rs`**: Q12 (`0..=4096`) fixed-point easing (`ease_out_cubic`, `ease_in_out_quad`, `ease_out_back`), `Tween`, quarter-wave `sin`/`cos` LUT, radial progress arcs (`draw_arc_deg`), and `u32`-aligned horizontal slide transition compositor (`blit_slide_horizontal`).
- **`src/hal.rs`**: clean-room drivers for `RTC` (`0x4000_c018/c01c`), `PMUADC` battery % (`0x4000_4214`), `I2C_0` `CST816T` touch (`0x15`), `I2C_1` `HX3918` HR/SpO2 (`0x44`) & `LIS2DH12` (`0x19`), `UART_1` GNSS `$GPGGA` (`0x4003_c008/c00c`), `GPIO` buttons/IRQ (`0x4006_8230..8244`), `PWM` backlight/motor (`0x4006_0000`/`0100`), `WDT`, `DE_FILL`, `SDMA2`, and RGB565 2D primitives.
- **`src/font.rs`**: original `5×7` monochrome bitmap font (zero external assets).
- **`src/ui.rs` & `src/main.rs`**: 4 fluid animated screens with 240 ms `ease_out_cubic` horizontal slide transitions (swipe left/right, tap nav pills, or press crown/side button):
  1. **Watchface**: emerald seconds progress arc, cyan `PMUADC` battery arc, live `HH:MM:SS` / `YYYY-MM-DD`, tap/button/battery pill, `SETTINGS`.
  2. **Sensors**: `SpO2` rim ring, pulsing coral heart dot, live `HR` bpm, `SpO2 %`, and `UART_1` `$GPGGA` GPS fix status.
  3. **Stopwatch**: `MM:SS.D` driven by `TIMER0` with sweeping arc, `START`/`PAUSE`, `RESET`.
  4. **Settings**: tweened brightness slider (`PWM0`), `VIBRATE ON/OFF` (`PWM1`), `BACK`.

## Manual Build
```bash
rustup target add thumbv7em-none-eabihf
cd os && cargo build --release
llvm-objcopy -O binary target/thumbv7em-none-eabihf/release/krono-os /tmp/opencode/krono_os.bin
../emu/target/release/krono-emu pack-ota /tmp/opencode/krono_os.bin /tmp/opencode/krono_os.ota --name krono_os.bin
../emu/target/release/krono-emu verify /tmp/opencode/krono_os.ota
../emu/target/release/krono-emu boot /tmp/opencode/krono_os.ota --dump-fb /tmp/opencode/krono_os.png
```
