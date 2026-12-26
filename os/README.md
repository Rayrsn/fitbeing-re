# Krono OS Starter (`os/`)

Minimal `#![no_std]` Rust custom OS skeleton targeting the **Zeblaze Btalk 3 GPS (`ATS3085S`)** memory map and verified `ACPT` 16 MiB SPI NOR layout.

## Build (when `thumbv7em-none-eabihf` is installed)
```bash
rustup target add thumbv7em-none-eabihf
cd os && cargo build --release
```

Then convert to a raw XIP binary (`.header` already includes the `0x200`-byte Actions pad), pack into `.ota`, verify, AOT-compile, and boot in `krono-emu`:
```bash
llvm-objcopy -O binary target/thumbv7em-none-eabihf/release/krono-os krono_os.bin
../emu/target/release/krono-emu pack-ota krono_os.bin krono_os.ota --name krono_os.bin
../emu/target/release/krono-emu verify krono_os.ota
../emu/target/release/krono-emu recomp krono_os.ota --name libkrono_aot_custom
../emu/target/release/krono-emu boot krono_os.ota --dump-fb out.png
```
*(Uses `llvm-objcopy`, already provided by LLVM — `arm-none-eabi-objcopy` also works if installed.)*

## Without ARM cross-toolchain
Use `python3 scripts/build_demo_os.py` to generate a real Thumb-2 demo OS `.bin` directly and test the full `pack-ota → verify → boot --dump-fb` loop in `krono-emu`.

## Debugging, Audio & Persistent Flash Flags
```bash
# Persist NOR writes across reboots
../emu/target/release/krono-emu boot krono_os.ota --nor custom_16m.img

# Attach GDB (arm-none-eabi-gdb / gdb-multiarch) over TCP RSP
../emu/target/release/krono-emu boot krono_os.ota --gdb 12349

# Export captured DAC_0 stereo PCM16 audio to RIFF/WAVE
../emu/target/release/krono-emu boot krono_os.ota --audio-wav out.wav --audio-rate 16000

# Start virtual Creek BLE bridge for tui/ or scripts/creek_ble.py
../emu/target/release/krono-emu ble-serve --port 19999
```
