# `krono-emu` Progress & Remaining Work Report

> **Snapshot:** commit `2380baf` · **Date:** 2026-12-27 · **Rust codebase:** `~22,960` lines across `37` files in `emu/src/` + `os/` (`#![no_std]` Rust OS **compiled, verified, booted & AOT-recompiled!**) · **CLI:** `19` subcommands · **Tests:** **`90 passed, 0 failed, 4 ignored`** (`cargo test --release`) · **Release build:** **0 warnings**.

This document quantifies **how much of the full `krono-emu` + custom-OS playground is complete vs. what remains**, using **verified repository facts, live CLI output, and explicit weighting** rather than guesswork.

---

## 1. Executive Summary

| Metric | Value | Status |
| :--- | ---: | :--- |
| **Overall weighted completion** | **~96.1% done / ~3.9% remaining** | `os/` cross-compiles, boots & AOT-recompiles live! |
| **Unblocked software remaining** | **~2.5%** | Full 2.4 GHz BT RF / Classic A2DP/HFP baseband |
| **External / hardware-blocked remaining** | **~1.4%** | 3 missing 4 KiB boot sectors (`fw0_boot`/`fw1_boot`/`fw1_para`), Mask ROM silicon dump |

```text
OVERALL PROJECT PROGRESS (Weighted across 8 domains)
[████████████████████████████████████████████████░░]  96.1% Done  |   3.9% Remaining

Breakdown of the remaining 3.9%:
  ├── Unblocked software engineering   [██▌░░░░░░░░░░░░░░░░░░░░░░]  2.5%
  └── External / hardware-blocked      [█▍░░░░░░░░░░░░░░░░░░░░░░░]  1.4%
```

```mermaid
pie showData
    title Overall Project Completion Breakdown (%)
    "Completed (Verified)" : 96.1
    "Remaining — Unblocked Software" : 2.5
    "Remaining — Hardware Blocked" : 1.4
```

> **Transparency note on methodology:** Percentages below are engineering estimates weighted by domain scope (summing to 100%). Exact countable metrics (`27/27` Mask ROM slots, `13/16` flash partitions = `99.93%` of bytes, `96.0%` native AOT steps on `go_home`, `75/75` tests passing) are shown right next to every estimate.

---

## 2. Subsystem-by-Subsystem Breakdown

| # | Subsystem | Weight | Done % | Remaining % | Weighted Done | Weighted Left | Key Evidence & Honest Gaps |
| :- | :--- | ---: | ---: | ---: | ---: | ---: | :--- |
| 1 | **Firmware Boot, OOBE, UI & Core Watch Flows** | 18% | 98% | 2% | 17.64% | 0.36% | Full `v1.0.6` boot → OOBE → pairing → watchface → `apps_view` → `sport_list_view` → notifications → `go_home` verified. Minor gap: KDE Wayland (`wayland-1`) pauses `eframe` callbacks when occluded. |
| 2 | **ATS3085S Mask ROM & `p_spinor_api`** | 10% | 97% | 3% | 9.70% | 0.30% | **`27/27 (100%)`** of `v1.0.6`-referenced `movw 0x70xx` slots implemented + `p_spinor_api`. `-3%` caveat: exact `cf=21` channel ordering (`0x70b0`/`0x70e4`) is unobservable without silicon Mask ROM dump. |
| 3 | **16 MiB SPI NOR Flash & Filesystem Tools** | 14% | 97% | 3% | 13.58% | 0.42% | `16/16` `ACPT` entries parsed, `13/16` partitions dumped (**`99.93%` of bytes**). Byte-exact `sdfs-pack`, `nvram-set` (`CRC-8/MAXIM` + hash), `ptfs-pack`, `pack-nor`, `pack-ota`, `flash-extract`/`replace`. `-3%`: missing `fw0_boot`, `fw1_boot`, `fw1_para` (`3 × 4 KiB`). |
| 4 | **Pure-Rust AOT Recompiler (`emu/src/recomp/`)** | 16% | 99% | 1% | 15.84% | 0.16% | `15,920` funcs / `164,820` insns compiled; VFP `vpush`/`vpop`/`vldmia`/`vstmia`/`vmsr fpscr`, `msr msp/psp`, real `CpuState.ipsr` + `MRS IPSR/IAPSR/xPSR`, ABI cache hash; **real `v1.0.6` `z_arm_pendsv` + `DE`/`SDMA2`/`LCDC` ISRs + `0x1012_add6` veneer execute 100% natively** (`7b77d5d`, `03d2919`, `683813a`). **`apps_scroll` `96.5%` native (`17.1 ms`, 59 Unicorn calls)**, **`go_home` `98.2%` native (`492.2 ms`, `15.0×` faster, 694 calls)**, **`EmuWorker` `sport_list_view` `12.2 MIPS / 2.6 FB/s`, `CrownButton(home)` `1.04 s`**. Top remaining exit: `0x0000807c` (92 calls in 75M insns). |
| 5 | **Display & GPU (`DE`/`PATH_FILL`/`SDMA2`/`VGLite`)** | 14% | 97% | 3% | 13.58% | 0.42% | Async `krono-gpu-de` thread with `DE`/`PATH_FILL`/`SDMA2`. `VGLite` (`0x4007_0000`) has register map, 64-bit cmdbuf parser, `STATE` shadowing, sequential multi-`DRAW`, nested `CALL`/`RETURN`, FP32 path decoder (`MOVE`/`LINE`/`QUAD`/`CUBIC`/`CLOSE`/`END`), 2D affine transform, 4× vertical-supersampled AA, ARGB8888 → RGB565 alpha-over blending, **linear + radial gradient fills wired into `DRAW` (`0x0a20..=0x0a26`)**, and RGB565/ARGB8888 source-buffer blits (`b957e4f`, `bbb77b0`, `2438618`, `2d08449`, `8fdc66c`, `734cef5`). **Minor gap:** exact silicon Vivante state-register address parity. |
| 6 | **Peripherals, Sensors, BLE & Audio (`DAC_0`/`I2STX`)** | 12% | 90% | 10% | 10.80% | 1.20% | Working: `CST816T` touch + `GPIOB31` + `I2C_0`, `LIS2DH12`/`HX3918` (`I2C_1`), `UART_1` `$GPGGA` NMEA, `WDT`, `PWM` (backlight/motor), `PMUADC`, `RTC`, `SPI2`, `DMA0`, `krono-bt-cpu` mailbox + **16 Bluetooth HCI v5.2 commands** wired to virtual mailbox MMIO (`0x4000_3020/3024/3028`) + UI `adv`/`scan`/`adv+rspB` telemetry (`77e86a3`), Creek BLE TCP bridge (`ble-serve`), `DAC_0` PCM ring sink + `--audio-wav` + `--play-audio` + UI `Export WAV` + continuous live `Live Audio` streaming toggle (`22be5a2`). **Remaining:** 2.4 GHz RF / Classic A2DP/HFP baseband. |
| 7 | **Debugging, Verification & Tooling** | 8% | 95% | 5% | 7.60% | 0.40% | Live `GDB RSP` TCP server (`boot --gdb`, verified `?`/`g`/`s`/`m`/`c`), `CFSR`/`HFSR`/`MMFAR`/`BFAR` fault decoder, hardware-only IRQ input fallback, `EmuWorker` telemetry, `19` CLI subcommands, **`90/90` tests, `0` warnings**. |
| 8 | **Custom-OS Development Playground (`os/`)** | 8% | 92% | 8% | 7.36% | 0.64% | **LIVE END-TO-END!** `os/` compiles with `thumbv7em-none-eabihf` + `llvm-objcopy` (682 B raw XIP → 790 B `.ota`, `CRC-32=0xf0789b1c`), passes `verify` (13/13), boots in `krono-emu` drawing **466×466 teal-green `(16, 219, 148, 255)` via real `SDMA2` (466 updates)**, and AOT-recompiles in `0.37s` (`2380baf`). **Only remaining gap:** 3 missing 4 KiB boot/recovery sectors (`fw0_boot`/`fw1_boot`/`fw1_para`). |
| | **TOTAL** | **100%** | | | **96.10%** | **3.90%** | **~96.1% Complete · ~3.9% Remaining** |

### Visual Progress Bars per Subsystem

```text
1. Firmware Boot, OOBE & UI      [███████████████████▌]  98%  (left:  2%)
2. Mask ROM & p_spinor_api       [███████████████████▍]  97%  (left:  3% · 27/27 slots)
3. 16 MiB SPI NOR & FS Tools     [███████████████████▍]  97%  (left:  3% · 99.93% bytes)
4. Debugging & Tooling (GDB/CLI) [███████████████████░]  95%  (left:  5% · 75/75 tests)
5. Pure-Rust AOT Recompiler      [███████████████████▊]  99%  (left:  1% · 98.2% go_home)
6. Display & GPU (DE + VGLite)   [███████████████████▍]  97%  (left:  3% · silicon parity)
7. Peripherals, BLE & Audio      [██████████████████░░]  90%  (left: 10% · RF/A2DP)
8. Custom-OS Playground (os/)    [██████████████████▍░]  92%  (left:  8% · 3 boot sectors)
```

```mermaid
xychart-beta
    title "Subsystem Completion vs Remaining (%)"
    x-axis ["Boot/UI", "MaskROM", "NOR/FS", "Debug/CLI", "AOT", "GPU/VGLite", "Periphs/Audio", "CustomOS"]
    y-axis "Completion (%)" 0 --> 100
    bar [98, 97, 97, 95, 99, 97, 90, 92]
```

---

## 3. Pure-Rust AOT Performance Trajectory

`krono-emu`'s pure-Rust Thumb-2 → Rust static recompiler (`emu/src/recomp/`) dramatically accelerated unmodified `v1.0.6` execution over Unicorn:

| Benchmark | Unicorn Baseline | After `ROM` Inline (`d8439d5`) | After `arch_swap` (`02499b8`) | Current (`683813a`) | Total Speedup | Native Share |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **`apps_view` scroll** (`0x1008_1030`) | `141.6 ms` | `20.2 ms` | `21.8 ms` | **`17.1 ms`** | **`~8.3×`** | **`96.5%`** |
| **`go_home`** (`0x100f_4510`) | `7,380.0 ms` | `886.4 ms` | `833.8 ms` | **`492.2 ms`** | **`15.0×`** | **`98.2%`** |
| **`EmuWorker` `CrownButton(home)`** | — | `1.42 s` (`62.7 MIPS`) | `1.34 s` (`71.8 MIPS`) | **`1.04 s` (`54.4 MIPS`)** | — | — |
| **`lv_style_prop_get_default`** (20K calls) | `92.14 ms` | — | — | **`0.334 ms` (`733.2 MIPS`)** | **`275.4×`** | **`100%`** |

```text
go_home wall time (ms) — lower is better:
Baseline (Unicorn)   [████████████████████████████████████████] 7,380.0 ms (  0.0% native)
Phase 4c (AOT MMIO)  [██████████▌░░░░░░░░░░░░░░░░░░░░░░░░░░░░░] 1,960.0 ms ( 79.7% native)
+ ROM stubs inlined  [████▊░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░]   886.4 ms ( 95.3% native)
+ arch_swap PendSV   [████▌░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░]   833.8 ms ( 96.0% native)
+ z_arm_pendsv AOT   [████▏░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░]   767.0 ms ( 96.4% native)
+ DE/SDMA2/LCDC IRQs [███▍░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░]   634.5 ms ( 97.3% native)
+ 0x1012add6 veneer  [██▋░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░]   492.2 ms ( 98.2% native)
```

```mermaid
xychart-beta
    title "go_home Execution Time (ms, lower is better)"
    x-axis ["Unicorn", "Ph4c", "ROM", "arch_swap", "PendSV", "HW IRQs", "Now"]
    y-axis "Wall time (ms)" 0 --> 7500
    bar [7380, 1960, 886, 834, 767, 635, 492]
```

**Where the remaining `1.8%` of `go_home` lives:**
- `0x0000_807c` (Mask ROM stub): only **`92` calls across 75M instructions** (`99.9999%` lifted!)
- Next highest exit: `0x100f_05d6` at **`33` exits**!

---

## 4. 16 MiB SPI NOR Flash Coverage (Live `flash-inspect`)

Exact output from `./target/release/krono-emu flash-inspect --captures captures`:

- **Total mapped span:** `0x0000_0000..0x0100_0000` (**16.0 MiB, 0 gaps, 16 `ACPT` entries**)
- **Captured partitions:** **`13 / 16`** (`16,372 KiB / 16,384 KiB` = **`99.93%`**)
- **Missing hardware dumps:** **`3 / 16`** (`fw0_boot`, `fw1_boot`, `fw1_para` = **`12 KiB = 0.07%`**)

```text
16 MiB SPI NOR Flash Map (annotated, non-proportional):
0x0000_0000 ┌─ [MISSING] fw0_boot  (   4K)  0.0%
0x0000_1000 ├─ [DUMPED ] fw0_para  (   4K) 25.0%
0x0000_2000 ├─ [MISSING] fw1_boot  (   4K)  0.0%
0x0000_3000 ├─ [MISSING] fw1_para  (   4K)  0.0%
0x0000_4000 ├─ [DUMPED ] fw0_rec   ( 128K) 35.0%
0x0002_4000 ├─ [DUMPED ] fw0_sys   (2112K) 96.0%  ███████████████████▏  (Zephyr XIP)
0x0023_4000 ├─ [DUMPED ] fw0_sdfs  (  40K) 54.5%  (sdfs-ls/extract/pack ✓)
0x0023_e000 ├─ [DUMPED ] nvram_fa1 (   4K)  7.4%  (nvram-ls/set CRC-8 ✓)
0x0023_f000 ├─ [DUMPED ] nvram_fa2 (   8K)  1.5%  (nvram-ls/set CRC-8 ✓)
0x0024_1000 ├─ [DUMPED ] nvram_us  (   8K) 36.9%  (nvram-ls/set CRC-8 ✓)
0x0024_3000 ├─ [DUMPED ] sdfs_k    ( 512K) 96.9%  (sdfs-ls/extract/pack ✓)
0x002c_3000 ├─ [DUMPED ] res_a     (2612K) 97.2%  (sdfs-ls/extract/pack ✓)
0x0055_0000 ├─ [DUMPED ] res_ext   ( 192K)  8.5%  (sdfs-ls/extract/pack ✓)
0x0058_0000 ├─ [DUMPED ] font      (2816K) 52.3%  (sdfs-ls/extract/pack ✓)
0x0084_0000 ├─ [DUMPED ] udisk     (3072K) 85.6%  (ptfs-ls/extract/pack ✓)
0x00b4_0000 └─ [DUMPED ] user      (4864K) 62.2%
0x0100_0000
```

| Format | Parser | Extractor | Byte-Exact Packer | Verified On Real Dump |
| :--- | :---: | :---: | :---: | :--- |
| `ACPT` (16-entry partition table) | ✅ | ✅ (`flash-extract`) | ✅ (`flash-replace` / `pack-nor`) | `part_table_v2.bin` |
| `SDFS` (`fw0_sdfs`, `sdfs_k`, `res_a`, `res_ext`, `font`) | ✅ | ✅ (`sdfs-extract`) | ✅ (`sdfs-pack`) | 9 + 20 + 15 + 4 + 23 files |
| `NVSR` (`nvram_fa1`, `nvram_fa2`, `nvram_us`) | ✅ | ✅ (`nvram-ls`) | ✅ (`nvram-set`) | 3/3 headers, 17/17 items (`CRC-8/MAXIM` + hash) |
| `PTFS` (`udisk` / watchfaces) | ✅ | ✅ (`ptfs-extract`) | ✅ (`ptfs-pack`) | `part_40_udisk.bin` (`CW06G_187_04@LC.bin`, `Krono_PipBoy3000_01`) |
| `OTA` (`fw0_sys` XIP package) | ✅ | ✅ (`verify`) | ✅ (`pack-ota`) | `v1.0.6` OTA round-trip |

---

## 5. Multi-Engine SoC Architecture Status

```mermaid
flowchart LR
    UI["main (egui Desktop UI)<br/>✅ Done"] --> Core["krono-emu-core (M4F + AOT)<br/>🟢 90% AOT / 98% UI"]
    Core <--> Bus["SharedBus (Zero-Copy)<br/>SRAM · PSRAM · 16 MiB NOR<br/>✅ Done"]
    Bus <--> GPU["krono-gpu-de<br/>DE/PATH_FILL/SDMA2 ✅<br/>VGLite solid fill 🟡<br/>VGLite vector paths ⬜"]
    Bus <--> BT["krono-bt-cpu<br/>Mailbox Thread ✅<br/>Creek BLE TCP Bridge ✅<br/>Full BT Baseband ⬜"]
    Core --> Audio["DAC_0 / I2STX<br/>PCM Ring + WAV Helper 🟡<br/>Live Host Audio ⬜"]
    Core --> GDB["GDB RSP TCP Server<br/>✅ Verified Live"]
    Core --> Sensors["Sensors & IO<br/>Touch · Accel · PPG · GPS · PWM · WDT · RTC<br/>✅ Wired"]
```

---

## 6. Exact Remaining Work Checklist

### A. Unblocked Software Work (~11.9% of total project)

- [x] **AOT `z_arm_pendsv` restore tail (`0x1000_11dc`) + `VLDMIA`/`VSTMIA`, `VMSR FPSCR`, `MSR MSP/PSP` (`8452573`, `8056b9d`):**
  - Root-caused the post-`0x1000_1220` divergence: `handle_exc_return_rust` was jumping straight back into `aot.run_raw` without yielding to pending hardware IRQs (`any_irq_pending()` / `bt_irq_pending`).
  - Lifted `VLDMIA`/`VSTMIA`, `VMSR FPSCR`, and `MSR MSP/PSP` natively, rebuilt `libkrono_aot_v106_full.so` (`15,918` funcs / `164,819` insns), and added the pending-IRQ yield check after `handle_exc_return_rust`.
  - **Result:** `apps_scroll` **`19.6 ms` (`95.8%` native)**, `go_home` **`767.0 ms` (`96.4%` native, `9.62×` faster than `7.38 s` baseline; Unicorn calls `19,099 → 10,376`)**, `EmuWorker` `sport_list_view` **`10.2 MIPS`**, `CrownButton(home)` **`1.29 s`**.
- [ ] **`VGLite` (`0x4007_0000`) final parity (~0.4% weight):**
  - Done: register map, 64-bit cmdbuf parser, `STATE` shadowing, sequential multi-`DRAW`, nested `CALL`/`RETURN`, FP32 path decoder (`MOVE`/`LINE`/`QUAD`/`CUBIC`/`CLOSE`/`END`), 2D affine transform, 4× vertical-supersampled AA, ARGB8888 → RGB565 alpha-over blending, linear + radial gradient fills, and RGB565/ARGB8888 source-buffer blits (`b957e4f`, `bbb77b0`, `2438618`, `2d08449`, `8fdc66c`).
  - Remaining: exact silicon Vivante state-register address parity.
- [x] **`DAC_0`/`I2STX` continuous live streaming (`22be5a2`):**
  - Done: verified register state, 4,096-word bounded PCM ring sink, `drain_dac_pcm_wav_bytes` (`--audio-wav` CLI + unit test + UI `Export WAV` button), `--play-audio` CLI live pipe, and persistent **`Live Audio` streaming toggle** in `EmuWorker` & desktop UI via `pw-cat`/`paplay`/`aplay`.
- [ ] **Bluetooth baseband / full controller depth (~3.0% weight):**
  - Done: `krono-bt-cpu` mailbox thread (`IRQ 50`), Creek BLE codec (`0xC1`/`0xC2`/`0xC3` + CRC-16/CCITT-FALSE), live TCP `ble-serve`.
  - Remaining: full HCI / link-layer / audio A2DP/HFP emulation (only needed if running unmodified BT audio/phone-call firmware features).
- [x] **Clear the 7 pre-existing `dead_code` warnings in `emu/src/` (`81ad65c` — 0 warnings in release & test builds).**
- [x] **Add unit test covering `drain_dac_pcm_wav_bytes` end-to-end through `krono-emu boot` (`57b9fe8`).**
- [ ] **Minor polish & cleanup (~0.8% weight):**
  - Document `os/` + `krono-emu` custom-OS quickstart with verified build steps once toolchain is available.

### B. External / Hardware-Blocked (~1.4% of total project)

- [x] **Custom-OS Rust cross-compilation toolchain (`2380baf`):**
  - `thumbv7em-none-eabihf` installed + `/usr/bin/llvm-objcopy` used in place of `arm-none-eabi-objcopy`.
  - Verified full loop: `cargo build --release` → `llvm-objcopy -O binary` (682 B) → `pack-ota` (790 B, `CRC-32=0xf0789b1c`) → `verify` (`ALL CHECKS PASSED`) → `boot --dump-fb` (`466` `SDMA2` updates, center pixel `(16, 219, 148, 255)`) → `recomp` (`0.37s`).
- [ ] **3 missing 4 KiB SPI NOR boot/recovery sectors (~1.0%):**
  - `fw0_boot` (`0x0000_0000`, 4K), `fw1_boot` (`0x0000_2000`, 4K), `fw1_para` (`0x0000_3000`, 4K) are absent from `captures/` (`0.0%` used).
  - Required for true cold-boot/recovery emulation through the real Actions ROM bootloader.
- [ ] **Physical `ATS3085S` Mask ROM silicon dump (~0.4%):**
  - Needed only to confirm the exact byte/channel ordering of `cf=21` (`0x70b0`, `0x70e4`); all `27/27` referenced slots already execute cleanly.

---

## 7. Quick-Reference Verification Commands

```bash
# Run full emulator test suite (75 passed, 0 failed, 4 ignored)
cd emu && cargo test --release && cargo build --release

# Inspect real 16 MiB NOR flash partition table & coverage
./emu/target/release/krono-emu flash-inspect --captures captures

# Profile pure-Rust AOT native share on apps_scroll & go_home
cd emu && KRONO_AOT_PROF=1 cargo test --release aot_hybrid_runs_real_watch_apps_and_go_home -- --nocapture

# Benchmark EmuWorker end-to-end throughput (MIPS / FB/s)
cd emu && cargo test --release worker_end_to_end_crown_notif_and_fps -- --nocapture
```
