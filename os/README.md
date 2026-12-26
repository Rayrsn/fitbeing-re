# `krono-os` v0.2.0

Clean-room `#![no_std]` Rust watch OS targeting the **Zeblaze Btalk 3 GPS (`ATS3085S`)** memory map inside `krono-emu`. Uses **zero assets from real firmware dumps** (original `5×7` bitmap font, vector bezel, and drivers).

## Quick Start (One Command)
```bash
# Launch interactive desktop GUI
./scripts/run_os.sh

# Headless smoke test + capture 466x466 PNG
./scripts/run_os.sh --dump /tmp/opencode/krono_os.png

# Attach GDB RSP debugger (`target remote 127.0.0.1:12349`)
./scripts/run_os.sh --gdb 12349

# Compile pure-Rust AOT module (.so)
./scripts/run_os.sh --recomp
```

## What's Included in v0.2.0
- **`src/hal.rs`**: clean-room drivers for `RTC` (`0x4000_c018/c01c`), `I2C_0` `CST816T` touch (`0x15`), `GPIO` buttons/IRQ (`0x4006_8230..8244`), `PWM` backlight/motor (`0x4006_0000`/`0100`), `WDT` (`0x4000_c200`), `DE_FILL` (`0x4006_c400`), `SDMA2` (`0x4007_8200`), and RGB565 2D primitives.
- **`src/font.rs`**: original `5×7` monochrome bitmap font (zero external assets).
- **`src/main.rs`**: double-buffered (`0x3808_0000 → 0x3800_0000` via `SDMA2`) 2-screen UI — live **Watchface** (obsidian & emerald ring, live `HH:MM:SS` / `YYYY-MM-DD`, tap/button counters, `SETTINGS` button) and **Settings** (`-20%`/`+20%` brightness driving `PWM0`, `VIBRATE` toggle driving `PWM1`, `BACK`).

## Manual Build
```bash
rustup target add thumbv7em-none-eabihf
cd os && cargo build --release
llvm-objcopy -O binary target/thumbv7em-none-eabihf/release/krono-os /tmp/opencode/krono_os.bin
../emu/target/release/krono-emu pack-ota /tmp/opencode/krono_os.bin /tmp/opencode/krono_os.ota --name krono_os.bin
../emu/target/release/krono-emu verify /tmp/opencode/krono_os.ota
../emu/target/release/krono-emu boot /tmp/opencode/krono_os.ota --dump-fb /tmp/opencode/krono_os.png
```
