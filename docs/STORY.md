# Cracking the Zeblaze Btalk 3 GPS: From APK to Emulated Watchface

*A documentary research chronicle of reverse engineering the FitBeing companion app, its Creek Wearable BLE protocol, the Actions Semiconductor ATS3085S firmware, a 16 MiB live SPI NOR flash dump, and booting the unmodified `v1.0.6` watch OS inside a custom Rust + Unicorn emulator.*

> **Scope & Dates:** Conducted December 21–22, 2026 against **FitBeing 2.8.15** (`com.watchic.app`) and a real **Zeblaze Btalk 3 GPS** (`leopard`, Actions Semiconductor `ATS3085S` / `10D6:B009`, HW ID `4058`, `466×466` AMOLED, `UC6228CI` GNSS) running stock firmware **`v1.0.6`** (`cps02_bymm01_v1.0.6_2025102410.ota`). Raw APKs, decompiled trees, live phone captures, and dumped flash partitions are excluded via `.gitignore`; every screenshot below comes from **real, unmodified `v1.0.6` firmware pixels** executed inside `krono-emu`.

---

## Table of Contents

1. [Act I — Cracked Open: Decompiling FitBeing 2.8.15](#act-i--cracked-open-decompiling-fitbeing-2815)
2. [Act II — Listening on the Air: Cracking the Wire Protocol](#act-ii--listening-on-the-air-cracking-the-wire-protocol)
3. [Act III — Building Our Own Ecosystem: TUI, Krono App & Custom Dials](#act-iii--building-our-own-ecosystem-tui-krono-app--custom-dials)
4. [Act IV — Operation Flash Dumper: 209 Bytes Against Real Silicon](#act-iv--operation-flash-dumper-209-bytes-against-real-silicon)
5. [Act V — Building `krono-emu`: First Heartbeat of a Virtual ATS3085S](#act-v--building-krono-emu-first-heartbeat-of-a-virtual-ats3085s)
6. [Act VI — The Pixel Odyssey: From Black Screen to Real Watchface](#act-vi--the-pixel-odyssey-from-black-screen-to-real-watchface)
7. [Chronological Milestone Index](#chronological-milestone-index)
8. [Reproducing the Captures](#reproducing-the-captures)

---

## Act I — Cracked Open: Decompiling FitBeing 2.8.15

Every hardware reverse engineering project begins with the companion app. Our target archive was `Fitbeing_2.8.15.xapk` (196 MB, SHA-256 `e9002aa9560123f35704ae1d66702b9d1ae1cbe819b69ae09d88ce3fd855d2ab`), containing five split APKs (`base.apk` + `split_0.apk`–`split_3.apk`), nine DEX files, and 54 `arm64-v8a` native libraries.

At first glance, two string hits in `base.apk` suggested React Native — a red herring. They belonged to `io.projectreactor`. The real app was **Flutter**, compiled with **Dart 3.9.2 (stable)** (`android_arm64`, built `Wed Aug 27 03:49:40 2025 -0700`) into a **77.7 MB `libapp.so`** (`eca4ce9`).

### Separating Signal from Noise

`split_0.apk` shipped a surprisingly eclectic zoo of native libraries ([notes/native_libs_and_channels.md](../notes/native_libs_and_channels.md)):

- **`libapp.so` (77.7 MB)** — the Flutter app and the entire Creek Wearable SDK (`creek_blue_manage`: 159 Dart files; `creek_protobuf_plugin`: 82 `.pb.dart` + 4 `.pbenum.dart` modules; 179 cloud network files).
- **`libcreekActRes.so` (1.9 MB) & `libindexconvert.so` (1.8 MB)** — Actions Semiconductor (`10D6`) watch-face image/BMP/index8 encoders. These later cracked open how custom watch faces are compiled.
- **`libcreek_gnss_algorithm.so` (11 KB)** — GNSS track post-processing for the watch's `UC6228CI` receiver.
- **`libgojni.so` (19.6 MB)** — looked tempting at first, turned out to be a Go WhatsApp bridge (`com.creek.whatsapp.wamobile.Wamobile`), completely unrelated to BLE.
- **Third-party baggage** — AMap, Mapbox, Microsoft Speech, FFmpeg, ONNX Runtime, Isar, MMKV, Opus, and Philips Sleep (`libpsp.so`).

### Enter `blutter`

Dart 3.9.2 AOT strips `.proto` field reflection and compiles `cmdIdToCoding`/`cmdIdToDecoding` tables straight into ARM64 machine code inside `libapp.so`. Running **`blutter`** recovered `CmdIdMapper::_map` and the object pool (`pp.txt`), yielding a **142 of 143 `CmdId` enum table** ([notes/cmd_id_table.md](../notes/cmd_id_table.md), `4370018`) — everything from `0x0001` (`device`) and `0x0002` (`time`) to `0x0016` (`watchDial`), `0x0020` (`log`), `0x010e` (`healthSync`), and `0x0113` (`message`).

We also extracted the `DeviceUpgradeRequestModel` cloud schema and built [scripts/check_firmware_update.py](../scripts/check_firmware_update.py) (`fae1031`), which later handed us the exact stock **`v1.0.6`** OTA image: `cps02_bymm01_v1.0.6_2025102410.ota`.

---

## Act II — Listening on the Air: Cracking the Wire Protocol

Static analysis gave us the vocabulary; a live **Android Bluetooth HCI snoop capture** (`btsnoop_hci_202612211252.cfa`) gave us the grammar (`27e10e9`, [notes/wire_protocol.md](../notes/wire_protocol.md)).

On the **Zeblaze Btalk 3 GPS**, all control traffic flows over a single BLE GATT service:

- **Service:** `00000ff0-0000-1000-8000-00805f9b34fb`
- **TX (Phone → Watch):** `00000001` (`write-without-response`, ATT handle `0x0026`)
- **RX (Watch → Phone):** `00000002` (`notify`, ATT handle `0x0028`, CCCD `0x0029`)

### The Framing

Our parser [scripts/parse_creek_btsnoop.py](../scripts/parse_creek_btsnoop.py) reassembled **190 / 190 frames** with zero dropped bytes:

```text
Single / First Packet (ctrl = 0xC1)
┌──────┬─────┬──────────┬─────┬──────────┬───────────┬──────────┬─────────┬───────┐
│ 0xC1 │ seq │ dir/type │ ver │ cmd_idBE │ len_LE    │ rsv[3]   │ payload │ crc16 │
│  1B  │ 1B  │   1B     │ 1B  │   2B     │   2B      │   3B     │  var B  │ 2B LE │
└──────┴─────┴──────────┴─────┴──────────┴───────────┴──────────┴─────────┴───────┘
Continuations (MTU 244 negotiated via 0x0022): ctrl = 0xC2 (middle), 0xC3 (final)
Checksum: CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF), stored little-endian
```

Two subtle details stood out immediately:
1. **`rsv[2] == 0x01`** on RX means the watch does not support that command (we observed this on `0x0027` track, `0x0030` waterAssistant, `0x0039` cardioFitness, `0x003f` trainingLoad, and `0x032a` voice_assistant).
2. **TX requests** omit the CRC trailer or send `00 00` for empty inquiries, while **RX replies** always carry a valid `CRC-16/CCITT-FALSE` trailer.

From those 190 frames we decoded **19 live `cmd_id`s**, the watch's real `protocol_device_info` (`deviceId=4058`, chip `"UC6228CI"`, screen `466×466` radius `233`), its exact `protocol_function_table` (`0x0015`), and its 7 installed watch faces (`3.0 MB` dial storage, `0x0016`).

---

## Act III — Building Our Own Ecosystem: TUI, Krono App & Custom Dials

Once the wire format worked, we didn't just write notes — we replaced the companion app (`fd02687` through `fb6c634`):

- **Python codec & cross-platform BLE client** ([scripts/creek_proto.py](../scripts/creek_proto.py), [scripts/creek_ble.py](../scripts/creek_ble.py)): pure-Python framing, protobuf codec, `0xD1`–`0xD8` file transfer framing, `bleak` backend (Windows/macOS/Linux) with a zero-dependency BlueZ D-Bus fallback on Linux.
- **Interactive Rich TUI** ([tui/](../tui/)): 9 tabs covering `Overview`, searchable 142/143 `CmdIds`, `GATT`, `Cloud`, in-memory `Auth`, `Tools`, `Docs`, `Settings` (with 4 switchable themes!), and a `btsnoop` `Frames` inspector.
- **Cloud API tooling** ([scripts/cloud_query.py](../scripts/cloud_query.py)): recovered login hashing (single `sha256`, Frankfurt default, raw `Authorization` header after debugging the Dart AOT snapshot in `b0cfbbd`), watch-face catalog, ephemeris/AGPS, user info, weather search, and signed S3 asset downloads.
- **Krono Mobile Companion** ([mobile/](../mobile/)): a React Native / Expo / TypeScript / Three.js companion app with a studio-lit interactive 3D titanium watch hero, real BLE control, an **ATS3085S watch-face compiler** (`mobile/src/protocol/dialCompiler.ts`, matching `DialTool::encode` byte-for-byte after dropping `pad4` alignment in `7d79275`), live OTA firmware flashing (`e9171f1`), and strict `0xD4` ACK handling (`cb13e95`, `9ed442b`).
- **Custom watch face generators** (`scripts/build_*.py`): procedural dials (Krono Orbital, Krono Terminal, quadrant typographic faces, OS-inspired collections, Fallout Pip-Boy Radar, Mickey/Minnie with rotating gloved-arm hands).

Live hardware testing caught real firmware quirks fast — like a `remindType` bug on `0x0113` notifications that crashed the watch until we switched to `remindType=14` (`2d80f02`), and a `48×224` radar sweep strip fix to avoid an ATS3085S reboot (`db47b0a`).

---

## Act IV — Operation Flash Dumper: 209 Bytes Against Real Silicon

To truly understand and emulate the watch — not just mock its UI — we needed **what lives outside the OTA file**: the bootloader parameters, factory/user NVRAM, SDFS resource packs (`/NOR:A`, `/NOR:B`, `/NOR:C`), 23 bitmap fonts, and the `PTFS` dial filesystem on the **16 MiB external SPI NOR flash**.

Instead of cracking the watch open with a hot-air gun and SOIC clip, we realized we already had **arbitrary OTA flashing over BLE**. So we built a **surgical, 209-byte in-place patch** to stock `v1.0.6` (`ebcdc36`, `b178fab`, `8ae52bd`, [notes/flash_dumper.md](../notes/flash_dumper.md)):

- **Total image size:** `2,095,800` bytes — *unchanged*.
- **Patch A (5 bytes @ `0x1003dc2c`):** keeps `log_operate == 1` as **Stop**, and forwards `op = 0` or `op >= 2` to the worker instead of returning early.
- **Patch B (204 bytes @ `0x1005c250..0x1005c31c`):** a freestanding Thumb-2 C function compiled with `clang -Oz` and linked via `ld.lld` directly into an unused slot, preserving the adjacent function untouched:
  - `op == 0`: streams the `0x300`-byte in-RAM `ACPT` partition table (`*(uint32_t*)0x3801c9c4`).
  - `op >= 2`: resolves partition ID `op` via stock `partition_get_by_id` (`0x100f1390`) and streams SPI NOR data in `<=240`-byte `[0xDB][seq][payload...]` chunks, finishing with `[0xDC][seq][err_i32_le]`.
- **Recomputed CRCs (8 bytes):** outer `0x482d9097`, inner `0x90774346` (vs stock `0x23385321` / `0xdba22700`).

### The Ring Buffer Lesson (v1 → v2)

First hardware flash worked cleanly — and immediately taught us a classic embedded lesson. **v1 stalled after 41–51 chunks (~10–12 KiB).** Why? Because the stock BLE notify ring buffer at `0x38094588` holds exactly **40 slots** (`0x2850` bytes), and our worker filled it faster than the radio could drain it.

**v2** added a two-line backpressure loop calling two stock firmware functions directly:
1. `log_ringbuf_is_empty()` (`0x1005f749`)
2. `os_sleep(10)` (`0x10039e47`)

That kept at most one chunk in flight (~4–5 KiB/s awake, zero stalls). Adding duplicate-notification dedup (BlueZ emitted two `PropertiesChanged` events per packet) and `--expected-size` (for partitions where the final `0xDC` end frame dropped) in [scripts/ble_dump_flash.py](../scripts/ble_dump_flash.py), we dumped **all 13 dumpable partitions — 16,764,928 bytes (15.99 MiB) — with zero sequence gaps**:

| Partition | ID | NOR Offset | Size | Verified Contents |
|---|---:|---:|---:|---|
| `fw0_boot` | 1 | `0x00000000` | 4 KiB | Skipped (`op=1` is Stop) |
| `fw0_para` | 2 | `0x00001000` | 4 KiB | `ACPT` partition table |
| `fw0_rec` | 3 | `0x00004000` | 128 KiB | `ACTH` recovery bootloader |
| `fw0_sys` | 4 | `0x00024000` | 2,112 KiB | **Exact bit-for-bit match** across all 2,095,692 flashed XIP bytes |
| `fw0_sdfs` | 5 | `0x00234000` | 40 KiB | `SDFS` (9 files incl. `bttbl.bin`, `bt_pth.bin`) |
| `nvram_fa1` / `fa2` / `us` | 6/7/8 | `0x0023e000`–`0x00241000` | 20 KiB | Factory & user `NVSR` key-value stores |
| `sdfs_k` | 20 | `0x00243000` | 512 KiB | `logo.sty`, `logo.res`, `admusic.dsp`, `*.act` |
| `res_a` | 10 | `0x002c3000` | 2,612 KiB | `bt_watch.sty`, `bt_watch.res`, 13 languages |
| `res_ext` | 11 | `0x00550000` | 192 KiB | Extended UI resources |
| `font` | 12 | `0x00580000` | 2,816 KiB | 23 fonts (`sans16..52`, `num16..160`) |
| `udisk` | 40 | `0x00840000` | 3,072 KiB | `PTFS` filesystem (2.69 MB used, incl. `/creek/dial.bin`) |
| `user` | 42 | `0x00b40000` | 4,864 KiB | User daily health records & `usrdata/*` |

After verifying the dump, we restored **stock `v1.0.6`** to the watch using [scripts/ble_ota_flash.py](../scripts/ble_ota_flash.py) (`--apply`): 8,661/8,661 chunks at 21.39 KiB/s, clean `0xD4` ACK (`d4000b`), and confirmed `CMD 0x0001` (`device_id=4058`, battery 58%).

---

## Act V — Building `krono-emu`: First Heartbeat of a Virtual ATS3085S

Before even flashing the dumper, we had started **`krono-emu`** ([emu/](../emu/)) — a Rust + Unicorn ARM Cortex-M4F virtual bootloader and firmware harness (`96037bb`). Getting stock Zephyr OS to breathe required peeling back layer after layer of Actions Semiconductor silicon:

1. **XIP & Memory Map (`2412417`, `15ccde3`):** Corrected the XIP payload offset to `0x006c`, mapped Flash, SRAM, cached PSRAM (`0x3800_0000`), and uncached PSRAM (`0x3400_0000`).
2. **Virtual Mask ROM (`32d280d` → `9ed00ac`):** Built a trampoline table at `0x0000_7000` with `bx lr; nop` stubs at `0x0000_8000` and implemented `memset`, `memcpy`, `strcpy`, `strcmp`, `strncmp`, `strchr`, `strlen`, and `cbvprintf` (which immediately streamed live `[ZEPHYR]` console logs!).
3. **`p_spinor_api` & Real Flash (`e36b5f0`, `812c986`):** Wired `0x0000_01a4` → `0x0000_7800` backed by `NorFlashImage` ([emu/src/flash.rs](../emu/src/flash.rs)), mounting the real 16 MiB NOR dump at `0x1200_0000` and placing the real `ACPT` partition table at `0x387f_f000`. All SDFS mounts (`/NOR:A`, `/NOR:B`, `/NOR:C`) and `_res_file_check` passed natively:
   ```text
   [ZEPHYR] ##@ _res_file_check: check_result(0) res_ver(109) font_ver(109) match_vres(109) match_vfont(109)
   ```
4. **Scheduler & Interrupts (`a883218` → `fd92f8c`):** Fixed `_kernel.ready_q.cache` (`0x3800a158`), SCB `ICSR` write-only `PENDSVSET`, `PMUADC` IRQ 51 (`exc 67`), and WFI timer wakeups so Zephyr booted cleanly all the way to `[GPU] power on`.
5. **Display Hardware (`869c9de`, `60bcd58`, `e3c863e`):** Mapped the real Actions display blocks:
   - **DE (Display Engine):** `0x4006_c000` (IRQ 49 / `exc 65`, W1C `0x4006_c30c`)
   - **LCDC:** `0x4006_4000` (IRQ 43 / `exc 59`, W1C `0x4006_4048`)
   - **SDMA ch2:** `0x4007_8200` (IRQ 39 / `exc 55`, W1C `0x4007_8004`, bus alias `-0x0400_0000`)
   - **VGLite:** `0x4007_0000` (`HW_IDLE = 0x7fff_ffff`)
   - **ROM `LZ4_decompress_safe` (`0x0000_7090`)**

And then the very first real pixels decoded out of `/NOR:A/bt_watch.res` (`0x18f594`, **40,052 non-zero bytes** at PSRAM `0x3802_4640`), blended into `wb1` (`0x2ffc_5796`), and copied by `SDMA2` into the full `466×466` RGB565 PSRAM framebuffer at `0x3813_7040`!

![First real firmware pixels: 304x82 Zeblaze welcome logo LZ4-decoded from /NOR:A/bt_watch.res](images/01_real_l2_logo.png)

*Figure 1 — The first real pixels produced by unmodified Zeblaze Btalk 3 GPS `v1.0.6` firmware inside `krono-emu`: the `304×82` ARGB8565 **Zeblaze** welcome logo decoded via Mask ROM `LZ4_decompress_safe` (`0x0000_7090`).*

---

## Act VI — The Pixel Odyssey: From Black Screen to Real Watchface

Getting past the splash screen meant coaxing the real **`launcher`** app to start without attached BT coprocessor or I2C sensors (still without modifying a single byte of firmware, `f770300`):

- Mirrored `fw0_sdfs` (`0x0023_4000`, 40 KiB) into XIP `0x1021_0000` so `bt_drv` loaded the real `bttbl.bin` (3,306 B) and `bt_pth.bin` (13,104 B).
- Skipped the secondary BT CPU IPC semaphore wait at `0x100d_c6ca`.
- Returned `0` from the unattached I2C sensor wrappers (`0x1005_646c`, `0x1005_6480`) to prevent `lis2dh12` from tripping the 10-error watchdog reboot at `0x1002_4e50`.
- Injected a single `MSG_BT_ENGINE_READY` (`0x1d`) into `main`'s event loop (`0x1000_2646`) once the welcome logo finished its 4 `SDMA2` band copies.

`main()` immediately deleted `view 41` (`welcome_view`), started `default_app: launcher`, CRC-checked `/PTFS://creek/dial.bin`, opened `/NOR:C/sans32.font` & `sans40.font`, and painted **`view 76` (`language_view`)**!

What followed is our favorite visual debugging progression of the entire project.

### Take 1 — First Light in `language_view` (Wait, What Is That?!)

![Initial view 76 capture showing rainbow diagonal glyphs, white alpha masks, and half of the old Zeblaze logo](images/02_view76_initial_de.png)

*Figure 2 — First capture of `view 76`. We could recognize the layout immediately, along with three simultaneous Display Engine bugs: (1) 1-bit `A1` font glyphs were being read as RGB565 (producing rainbow stripes), (2) 8-bit `A8` rounded-rect masks were solid white, and (3) half of the old **`Zeblaze`** logo (`)laze`) refused to die!*

### Take 2 — Adding `A1` & `A8` Glyph/Mask Blending

Skipping self-blends (`l_addr == wb_addr`) and implementing packed **1-bit MSB-first `A1` glyphs** plus **8-bit `A8` alpha masks** tinted with `l_def_color` instantly transformed the rainbow stripes into razor-sharp typography:

![view 76 after adding A1 font glyphs and A8 rounded-rectangle masks](images/03_view76_a1_a8_fonts.png)

*Figure 3 — `Language` and `Next` snapped into focus — still haunted by the phantom `laze` in the middle band.*

### Take 3 — The Word-Addressed Fill Discovery

Inspecting the `DE` register dump showed `color_fill_size = 0x009a_00e8`: `(0xe8 + 1) = 233`, exactly **half** of `466`! On the ATS3085S Display Engine, `color_fill_pos` / `color_fill_size` X units are **32-bit words (2 × RGB565)**, so `233 × 4 = 932 B = wb_stride` (`0x3a4`). Fixing the unit wiped the phantom logo clean:

![view 76 after fixing DE color_fill X width to 32-bit words](images/04_view76_word_fill.png)

*Figure 4 — The ghost logo is gone! Now we could see a subtle dark `#000000` seam across the middle of the `#101010` card.*

### Take 4 — Disassembling the DE Driver: Bit 5, Direct `l2` Blits & the Globe Icon

Disassembling the firmware's own DE submit path (`0x101f6f54` / `0x101f727c`) caught two more hardware truths (`2e40f6e`):
- `color_fill_en` is **`DE_CTL` bit 5 (`0x20`)**, *not* bit 29 — and `fill_color` holds a packed RGB565 pair (`0x1082_1082` = `#101010`).
- When `ctl = 0x0000_0200` (no layer-blend enable bits and no fill bit), the DE performs a **direct single-layer `l2` blit** — which turned out to be the `40×40` RGB565 **globe icon**!

![view 76 with the globe icon and uniform #101010 card fill](images/05_view76_globe_and_card_fill.png)

*Figure 5 — Seamless `#101010` card fill and a crisp globe icon! One question remained: where were the language names inside the card?*

### Take 5 — One Missing C Function: `strcat` (`0x0000_7054`)

Tracing `language_view`'s `lv_roller` setup at `0x1012_d8c2` revealed the answer in one line:
```text
[SNPRINTF] dst=0x2ff87ea8 fmt="%s\n" arg="English"
[LV-ROLLER] opts_ptr=0x2ff87d18 opts=""
```
The firmware built its 12-language string using **`0x100f0bfc`**, a one-instruction wrapper to Mask ROM slot **`0x0000_7054` (`strcat`)**, which was still unimplemented! Adding `strcat` in [emu/src/rom/mod.rs](../emu/src/rom/mod.rs) immediately loaded all 12 languages and brought the entire screen to life:

![Complete unmodified first-boot Language OOBE screen with English and Deutsch](images/06_view76_complete_strcat.png)

*Figure 6 — Complete, pixel-accurate first-boot **`Language`** screen (`view 76`), with `English` selected in crisp white `sans40.font` and `Deutsch` fading below in muted grey.*

### Take 6 — Skipping OOBE into the Real Chronograph (`view 59`)

Why was the emulator showing first-boot `Language` at all? Disassembling `binding_view_init` (`0x1009_a508`) showed `usrdata/bindinfo` byte `0x3800_7bfd`: `1` means unbound (OOBE), **`2` means paired** (go straight to the watchface!). With `skip_oobe` setting `0x3800_7bfd = 2` at `0x1009_a522` (wired to `--skip-oobe` in CLI and the `Skip OOBE` checkbox in `krono-emu ui`), `launcher` opened **`plate_view_handler: view(59)` (`CW06G_187_04@LC`)**:

![Real CW06G_187_04@LC chronograph watchface background rendered without hands](images/07_dial_ui_background.png)

*Figure 7 — The real **`CW06G_187_04@LC`** chronograph watchface from `/PTFS://creek/dial.bin` rendered on the very first attempt — brushed-metal sub-dials, mechanical gears, rose-gold indices, and zero hands!*

### Take 7 — Three Mask ROM Graphics Stubs (`0x70b8`, `0x70d0`, `0x70ec`)

The ROM stub logger immediately told us what drew the missing hands:
- **`0x0000_70b8`**: `sw_blend_argb8888_over_rgb565` (unrotated sub-dial needles)
- **`0x0000_70d0`**: `sw_rotate_matrix_init` (pivot, angle in tenths of a degree, scale)
- **`0x0000_70ec`**: `sw_blend_argb8888_transform_over_rgb565` (inverse-rotated BGRA8888 alpha blend over RGB565)

Implementing all three gave us all 7 hands and sub-dial needles immediately — just hovering slightly above center:

![CW06G_187_04@LC watchface with hands rendered shifted up by pivot offset](images/08_dial_ui_hands_offset.png)

*Figure 8 — All hands and sub-dial needles alive! The rotated hands (`0x70ec`) were missing `- px` / `- py` in `(dx, dy)`.*

### Take 8 — Dead Center at 4:00:00, Saturday

Subtracting the pivot offset (`dx = (x1 + x) - px`, `dy = (y1 + y) - py`) locked every single hand and needle dead-center to the pixel:

![Final pixel-perfect CW06G_187_04@LC chronograph watchface rendered live by unmodified v1.0.6 firmware](images/09_dial_ui_complete.png)

*Figure 9 — The unmodified Zeblaze Btalk 3 GPS **`v1.0.6`** firmware running live in `krono-emu`, rendering **`CW06G_187_04@LC`** at emulated RTC **`2016-12-31 16:00:00`**: hour hand locked on **4:00** (`120.0°`), minute and rose-gold second hands locked on **12:00** (`0.0°`), steps/calories/distance needles centered, and the bottom weekday needle pointing straight at **`SAT`** (`257.0°`).*

---

## Chronological Milestone Index

| Date | Commit | Milestone |
|---|---|---|
| 2026-12-21 | `4c17344`–`eca4ce9` | Initialized workspace, inventoried `Fitbeing_2.8.15.xapk`, identified Flutter/Dart 3.9.2 & native libs |
| 2026-12-21 | `9b3c6f9`–`4370018` | Mapped GATT/SPP/cloud APIs, parsed `btsnoop` (190/190 frames), extracted 142/143 `CmdId` table via `blutter` |
| 2026-12-21 | `fd02687`–`fb6c634` | Built cross-platform BLE codec/client, Rich TUI, Krono 3D mobile companion, custom dials, and OTA flasher |
| 2026-12-22 | `96037bb`–`cfa54ec` | Built `krono-emu` (Rust + Unicorn Cortex-M4F), booted Zephyr OS to `[GPU] power on` |
| 2026-12-22 | `ebcdc36`–`8ae52bd` | Patched `v1.0.6` BLE flash dumper (v2 backpressure), dumped 13/13 partitions (15.99 MiB), restored stock `v1.0.6` |
| 2026-12-22 | `812c986`–`60bcd58` | Mounted real 16 MiB NOR dump, emulated `DE`/`LCDC`/`SDMA2`/`VGLite` + ROM `LZ4`, rendered real **Zeblaze** logo |
| 2026-12-22 | `e3c863e`–`f770300` | Wired `466×466` PSRAM FB into GUI, booted `launcher` (`view 76`), added `A1`/`A8`/word-fill & `--dump-fb` |
| 2026-12-22 | `2e40f6e` | Fixed `DE_CTL` bit 5, direct `l2` blit, ROM `strcat` (`0x7054`) & rotated gfx stubs (`0x70b8`/`0x70d0`/`0x70ec`); verified `view 76` & `view 59` (**10/10 tests passing**) |
| 2026-12-22 | `05b4e1a`–`d901837` | Modularized `emu/src/`; removed `PendSV` RAM hack; added `I2C_0/1` FIFO+IRQ, signature-based `FirmwareProfile`, exact `DE_CTL1`/`lx_abmp_ctl` decoder, host-synced `RTC`, `60 Hz` `LCDC` TE VSync, `CST816T` `tp_queue`, `PMUADC` `BATADC`, and UI full-speed boot loop (**16/16 tests passing**) |
| 2026-12-25 | `8796354` | Fixed `Real FW FB` input lockout and mock-UI overlap; verified Actions `I2C_0/1` `FIFOSTAT` silicon model; mapped real `GPIOB` pin 31 touch IRQ (`IRQ 37` / `exc 53`) into `tp_queue` (**31/31 tests passing**) |
| 2026-12-26 | `ed8abef` | RE'd `ui_service` display vsync (`0x1007_da10`) → `input_pointer_proc` (`0x1012_9654`) → gesture manager (`0x101b_7d20`); routed `inject_touch_and_pump` through the native gesture pipeline and added `view_surface_signature` texture refresh + post-touch vsync pumping so OOBE Page 1 (`bind_welcome_view`) swipes live to Page 2 (`appguide_view` QR code) (**32/32 tests passing**, 2 ignored) |
| 2026-12-26 | `40e4d44`–`65d4ad5` | Added signature-resolved `bind_event_cb` (`0x1008_e9f8`) + `ble_is_connected` (`0x100f_4fbc`), freed-header filter in `composite_view_surfaces_rgba`, **Pair (FitBeing)** button rendering real `"Well Done"` `bind_result_view` (`0x4f`/79), and fixed `watch_panel` overflow / flash row overlap |
| 2026-12-26 | `ceda5c4`–`e3448b3` | Added `bind_result_done` (`0x1009_8d28`), guarded `k_thread_priority_set` (`0x100f_05d4` → `+0x48`) during `call_thumb_fn`, and defaulted `skip_oobe` to `false` in the desktop UI |
| 2026-12-26 | `9be6904` | Added built-in `egui` visual test harness (`--script`, `--screenshot-dir`, `--skip-oobe` + `metrics.jsonl` frame profiler); fixed `0x4001_8004` `CACHE_OP_CTL` self-clear (cutting `gui_oobe` from **79.2 s → 22.9 s**), added non-blocking `pending_touches` queue with move coalescing, adaptive 12 ms preload bursts, hid `Pair (FitBeing)` once paired, and disabled mock-only controls in `Real FW FB` (**33/33 tests passing**, 2 ignored) |
| 2026-12-26 | `fc29430` | Wired real firmware physical buttons in `Real FW FB`: red button → `sport_list_view` (`0x100e_0f48`, view `0x58`/88), crown click → `activity_list_view` (`0x100d_df5c`, view `0x61`/97) / `go_home` (`0x100f_4510`, view `59`), non-blocking `pending_crown` scroll with live knurling rotation, plus `key`/`scroll` harness commands |
| 2026-12-26 | `8d0d4d5` | Moved `EmulatorSession` + Unicorn onto a dedicated `krono-emu-core` worker thread (`emu/src/ui/worker.rs`) with immutable `UiSnapshot` + `Arc` framebuffer delivery; cut UI frame times from **6,195 ms max → 10–19 ms max** (**0.5 ms avg, 0.8–0.9 ms p95**) across all 3 GUI suites |
| 2026-12-26 | `a455a52` | Fixed ROM `cbvprintf` (`0x0000_707c`) to write into `snprintf_out` (`0x1002_8581`, `{cur, rem}` ctx) and honor `%0N` zero-pad/width — unlocked all `sport_list_view` labels (`Outdoor Running`, `Outdoor Walking`, `Trail Running`) AND the user's real active custom watchface **`Krono_PipBoy3000_01`** from NOR flash (**34/34 tests passing**, 2 ignored) |
| 2026-12-26 | `67609ba` | Fixed Crown click to call real `open_app_list()` (`0x100d_2100`, selects `apps_waterfall_view` `0xd0` / `apps_view` `0x86` with presenter `0x101b_4c44`, zero stack overflow!) showing real **`Activity` / `Workout` / `Workout Records`**; fixed `SDMA2` 2D overlap copy order + 32-bit solid fill word; added `real_firmware_crown_opens_apps_waterfall_view` (**35/35 tests passing**, 2 ignored) |
| 2026-12-26 | `ae389a4` | Discovered and emulated Actions DE `PATH_FILL` / `WB_FILL` (`0x4006_c400`–`0x4006_c438`, `cmd->type = 7` at `0x101f_683e`–`0x101f_68bc`), used for odd widths and unaligned dst/stride fills; fixed **both** the black middle band on notification detail cards (`y=145..298`, `0x18c3` `#181818`) **and** fast-scroll diagonal tearing/ghost cards across `429 px`/`439 px` SRAM bands, plus solid workout pill backgrounds! Reordered `de_irq_pending` before `sdma2_irq_pending` and flushed queued DE fills/writebacks ahead of `SDMA2`. Added `real_firmware_de_fill_renders_notification_cards_without_tearing` (**36/36 tests passing**, 2 ignored) |
| 2026-12-26 | `fdd190a` | Fixed real crown scrolling (`indev_encoder_proc` at `0x1002_385e` zeroes `enc_diff` unless `LV_INDEV_STATE_PRESSED = 1` + detent magnitude `±8..24`, scrolling both `apps_waterfall_view` **`45,646` px** and `sport_list_view` **`64,627` px** with moving green focus ring onto `Outdoor Walking`), fixed **`778 ms` off-screen `plate_dial_tick()` freeze** in `worker.rs` (gating RTC ticks on `!crown_app_list_open && !vsync_active && !has_pending_input`), replaced global per-instruction `add_code_hook(0, u64::MAX)` with exact-address profile hooks + `add_block_hook`, batched `SDMA2` 2D copies, optimized `decode_rgb565_to_rgba`, throttled snapshot metadata cloning to 250 ms, added live `MIPS | FB/s` status readout, fixed `gui_thread_check` (`0x100a_4682`) false-positive warnings during `call_thumb_fn`, fixed `finish_pair()` landing directly on **`Krono_PipBoy3000_01` (`view 59`, `18,027` green px)** instead of `Suggestions` (`view 51`), and handled `%*` in `format_cbvprintf` (**37/37 tests passing**, 2 ignored) |
| 2026-12-26 | `ca8f3b2` | Implemented missing Actions Mask ROM slot **`0x0000_70cc`** (`sw_transform_area_get_bound`, 14-arg bounding-box scale/rotate around pivot) — fixed squashed/vanishing icons on scrolled **`apps_view` (`0x86`)** (`green_px: 0 → 12,326`, crisp curved waterfall `Workout` / `Workout Records` / `Steps` icons!). Added `topmost_view_id()` (reading `ui_view_entry_t + 0x10` directly from flash) and gated `tick_watchface()` inside `EmulatorSession`, cutting off-screen stalls on `apps_view` (`134`), `sport_list_view` (`88`), and `notifications` (`67`) from **`752–778 ms` → `0.00 ms`**. Verified updated `gui_notif.script` swipe coordinates (`233,35→233,410`, `233,180→233,340`) cleanly open & scroll `view 67` (**37/37 tests passing**, 2 ignored) |
| 2026-12-26 | `cc4456a` | Profiled `pump_lvgl_task_handler()` on `view 59` (`de=0.2 ms`, `sdma=0.0 ms` — **96% of all CPU time** was firmware software `LZ4` `0x1007_75c0` [67%] + unaligned `memcpy` `0x1009_1a64` [29%]!). Accelerated both via signature-resolved exact-address hooks (`sw_lz4_addr`, `sw_memcpy_addr`), cutting `view 59` `tick_watchface(1000)` from **`735 ms` → `86.9 ms`** (`d_steps: 5.33M → 465K`, **8.5× faster!**). Fixed `worker.rs` touch-down coalescing bug (previously collapsed fast swipes into stationary taps, blocking `gui_notif.script`!), switched `emu_mips` to `hook_total_steps()`, and added `worker_end_to_end_crown_notif_and_fps` (**38/38 tests passing**, 2 ignored) |
| 2026-12-26 | `bd4970b` | Exposed `topmost_view_id` on `UiSnapshot`, drained `EmuWorker` input queue **before** `step_n(60_000)` (zero idle-wake input latency), derived `CrownButton` open/home toggle from real `topmost_view_id() == Some(59)`, and verified the **full** `EmuWorker` round-trip (`view 59` → `apps_view 134` + scroll → `sport_list_view 88` + scroll → `CrownButton` → `view 59` [rebuilds full 3-view launcher carousel, `~7.26 s`] → `notifications 67` swipe open [`diff=135,634`, `6.8 FB/s`] → swipe-up close → `top_vid == Some(59)` in `0.23 s`!). Profiled `apps_view` `scroll1` (`148.8 ms`): pure LVGL style lookups (`_lv_obj_style_get_prop_core` @ `0x100f_3174` / `0x100e_f732`), no bulk copy/LZ4 bottleneck left (**38/38 tests passing**, 2 ignored) |
| 2026-12-26 | `4b1572c` | Built true multi-engine parallel `ATS3085S` SoC architecture matching real hardware: **`SharedBus`** (`emu/src/cpu/bus.rs`, 4 KiB-aligned host SRAM 2 MiB + PSRAM 8 MiB mapped zero-copy via `uc.mem_map_ptr` + read-only Flash/NOR snapshots), **`GpuEngine`** (`krono-gpu-de` OS thread executing `DE`, `PATH_FILL`, and `SDMA2` asynchronously in parallel with the M4F, synchronized by `Acquire`/`Release` completion fences at IRQ 49 / IRQ 39 and `read_framebuffer_rgba` — **`10,054` real async GPU/DMA jobs** completed in the full round-trip!), and **`BtEngine`** (`krono-bt-cpu` OS thread owning async BTC reset/mailbox IRQ 56/50 handshake; BLE RF/Classic DSP not emulated). Added live `Engines: M4F + GPU/DE (N jobs) + BT (...) · view V` telemetry to the desktop UI (**38/38 tests passing**, 2 ignored, **0 new warnings**) |
| 2026-12-26 | `2742e36` | Eliminated Unicorn's per-call watchdog `pthread_create`/`pthread_join` overhead in `call_thumb_fn` by changing `emu_start(..., timeout = 8_000_000, ...)` → **`timeout = 0`** (already bounded by `total_budget` and `exc_iters`): **`ui_vsync_cb` `2.1 → 0.6 ms` (3.5× faster)**, `apps_view` `scroll1` `152.8 → 124.0 ms` (`7.4 → 9.2 MIPS`), `sport_list_view` `3.6 → 6.3 MIPS`, `go_home` `7.38 → 6.11 s` (`10.7 MIPS`), `notif_closed` `0.28 → 0.05 s` (**5.6× faster**). Raw micro-bench confirmed Unicorn itself runs tight loops at `677 MIPS` (`541 MIPS` with block hook), while real `v1.0.6` LVGL (`432K` short indirect-branch blocks @ `281 ns/block` inside `emu_start`) sets the architectural ceiling at ~6–11 MIPS (**38/38 tests passing**, 2 ignored) |
| 2026-12-26 | `f22f9db` | Added Phase 1 pure-Rust static recompilation module (`emu/src/cpu/recomp.rs`) operating zero-copy over `SharedBus` SRAM/PSRAM/Flash/NOR, lifting `v1.0.6` LVGL style lookup hot cluster (`lv_obj_get_style_prop` `0x100f_3174`, `lv_style_get_prop` `0x100e_f732`, `lv_style_get_prop_flags` `0x1006_5614`, `lv_style_prop_get_default` `0x100d_c3b0`) behind exact signature resolution and differential Unicorn verification (`recomp_style_lookup_matches_unicorn_and_bench` passing `0..=0x78` + `0xffff`). Cut `apps_view` `scroll` **`141.6 → 112.7 ms`** (`1,135K → 824K` Unicorn steps, **1.26× faster**), lifted `watchface` **`0.9 → 3.0 FB/s`** and `apps_view` **`1.0 → 1.9 FB/s`** (**39/39 tests passing**, 2 ignored, 0 new warnings) |
| 2026-12-26 | `74be6fe` | Phase 3a AOT fixes: multi-region `discover_cfg_multi` (Flash XIP + live SRAM `.ramfunc`), cold slow-path memory helpers (`resolve_ro_slow`), `ldr pc` jumps (`0x100e_c85c`, `0x100f_4996`), and `msr`/`cps` basic-block leaders (`0x1005_9f4c`, `0x2ff6_15d6`) |
| 2026-12-26 | `37850c9` | Compiled full traced **15,892-function / 164,586-insn** Flash+`.ramfunc` AOT module (`libkrono_aot_v106_full.so`, 20 MB), wired `enable_aot_cached()` into `EmuWorker` and desktop UI (`Engines: M4F/AOT + GPU/DE + BT`), and verified live end-to-end speedups: **`apps_view` `scroll`** **`85.3%` native** (**`1,071,356` insns in `6.3 ms` = `170.1 MIPS`**; total **`141.6 → 108.0 → 65.8 → 43.6 ms`**, **`3.25×` faster**), **`go_home`** **`73.6%` native** (**`49.8M` insns in `257.6 ms` = `193.3 MIPS`**; total **`7.38 s → 6.03 s → 4.41 s → 2.55 s`**, **`2.90×` faster**), `EmuWorker` **`CrownButton(home)` `3.07 s` (`22.1 MIPS`)**, **`notif_closed` `0.00 s`**, `gpu_jobs=10,186` |
| 2026-12-26 | `efac220` | Added `mrs ipsr`/`apsr`/`xpsr`/`faultmask` and `msr basepri_max` in `emu/src/recomp/emit.rs` (`libkrono_aot_v106_full.so`, **15,909 funcs / 164,596 insns**), eliminating `0x100f_4b6e` and `0x2ff6_049c`: **`apps_view` `scroll`** **`88.6%` native** (**`40.3 ms`**), **`go_home`** **`76.7%` native** (**`2.30 s`**), `EmuWorker` **`CrownButton(home)` `2.82 s` (`24.3 MIPS`)**, **`sport_list_view` `7.4 MIPS`** |
| 2026-12-26 | `20f319c` | Added zero-Unicorn persistent `run_raw` loop + in-place `mmio_read`/`mmio_write` callbacks (`29b9ac0`, `1731a18`, `SCB->ICSR` deferral). Rebuilt `libkrono_aot_v106_full.so` in `264.7 s`: **`apps_view` `scroll` `29.4 ms` (`89.6%` native, `4.8×` faster)**, **`go_home` `1.96 s` (`79.7%` native, `3.8×` faster)**, `EmuWorker` **`CrownButton(home)` `2.57 s` (`26.3 MIPS`)**, **`sport_list_view` `7.9 MIPS / 2.0 FB/s`**, **`notif_closed` `0.00 s`** |
| 2026-12-26 | `27a36f9` | Built custom-OS playground foundation across 12 small commits: coherent PSRAM (`0x3400_0000`↔`0x3800_0000`) + writable NOR 1→0 + byte-exact 16-entry `ACPT` parser (`4c69879`); `flash-inspect`, `pack-ota`, and `pack-nor` CLI tools (`d588d37`); Cortex-M4F `CFSR`/`HFSR`/`MMFAR`/`BFAR` fault decoder (`fd26401`); hardware-only IRQ input fallback (`19308b5`); `krono-emu recomp <ota>` CLI (`f95ec68`); `#![no_std]` Rust custom-OS starter (`os/`) + `scripts/build_demo_os.py` (`71a4b92`); GDB RSP codec + TCP loopback server (`c663481`, `1c7fc3d`); live `ACPT` partition map tab in `krono-emu ui` (`59385a1`); `SensorState` + `$GPGGA` NMEA FIFO wired into `HX3918`, `UART_1`, and `WDT` (`a949676`, `41bf413`); and `flash-extract`/`flash-replace` CLI (`c1fabde`) |
| 2026-12-26 | `playground-cli` | Completed end-to-end playground wiring in 5 small commits: fixed `SDMA2` base (`0x4007_8200`) and verified `466×466` RGBA teal-green PNG `(0, 219, 148, 255)` (`211844b`); wired persistent `--nor <img_path>` (`08fabfb`); wired live `--gdb <port>` RSP debugging verified over TCP (`687b362`); added live Virtual Sensors & GNSS UI controls (`e02e93d`); and added `sdfs-ls`/`sdfs-extract` (`a24cd6d`) (**51/51 tests passing**, 4 ignored) |
| 2026-12-27 | `014a22e`–`4d8e6d3` | Fixed custom-OS `WFI` false-positive halt & unified GPIO touch/crown/button IRQs (`6bbf360`, `249e06f`, `01e19da`), added non-skipping `./scripts/run_os.sh --test` + GitHub CI (`dd920c1`), modularized `os/` into `hal/`, `gfx/`, `ui/`, `state`, `input`, `gps` (`014a22e`), extracted `*_tests.rs` & split `cpu/tests.rs` into 7 submodules (`9321a36`, `4d8e6d3`; **95/95 tests, 0 warnings**) |
| 2026-12-27 | `c6d644b`–`v0.8.0` | Transformed `krono-os` into a watchOS/Wear OS-inspired clean-room OS: **v0.5.0** Inter v4.1 packed A4 AA font atlases (`62.6 KiB`, `scripts/gen_font_atlas.py`, `c6d644b`), **v0.6.0** OLED glass surface system + gradient arcs + parallax blit + 16 A4 vector icons (`scripts/gen_icons.py`, `202477f`), **v0.7.0** 3 watchfaces (`Solar`, `Chrono`, `Rings`), `Health`, `Stopwatch`, `Control Center` w/ scrubbable brightness slider & 2×2 quick toggles (`4cc5999`), and **v0.8.0** 4×4 Bayer-dithered dark glass gradients + smooth rim fade + opposite-drift parallax + SDMA2-settled E2E screenshots (`91,668 B`, zero warnings) |
| 2026-12-26 | `3f8fbf4` | Added byte-exact `pack_sdfs` + `sdfs-pack` CLI (`2a0c11b`), virtual Creek BLE codec (`a3ef650`), and VFP `vpush`/`vpop` decoder (`3f8fbf4`) |
| 2026-12-26 | `a13869a` | Wired live Creek BLE TCP server (`krono-emu ble-serve`, `bcfeaa9`), confirmed `res_a`/`res_ext`/`font` are all `sdfs.bin`, added `NVSR` parser + `nvram-ls` (`66ac7f4`); **57/57 tests passing** |
| 2026-12-26 | `abbf698` | Decoded & verified Actions `PTFS` (`udisk`, `9f562cf`) and `NVSR` CRC-8/MAXIM + hash (`pack_nvsr` + `nvram-set`, verified 3/3 headers & 17/17 items, `a98e80e`); **59/59 tests passing** |
| 2026-12-26 | `e2034f6` | Added `pack_ptfs` + `ptfs-pack` CLI (`5548512`) and Mask ROM `0x703c` (`strrchr`) + `0x7050` (`strtok_r`) (`9cc3375`); **61/61 tests passing** |
| 2026-12-26 | `e7f0c45` | Implemented verified Mask ROM Q30 trig `0x70c0` (`sw_cos30`) + `0x70c4` (`sw_sin30`) (`a269489`, **20/27** slots); **62/62 tests passing** |
| 2026-12-26 | `7804d0b` | Recovered exact `ATS3085S` `PWM` (`0x4006_0000`, stride `0x100`, 4 ch) & `Audio` (`0x4005_c000`) (`4829cd1`); **63/63 tests passing** |
| 2026-12-26 | `5cc4363` | Verified `VGLite` `hal_peek`/`hal_poke` register map (`0x4007_0000` soft-reset self-clear, `vglite_cmd_trigger`, `3e76cc9`) |
| 2026-12-26 | `a2ff013` | Added Vivante `VGLite` 64-bit command-buffer parser (`emu/src/cpu/vglite.rs`, `8d13bc1`); **64/64 tests passing** |
| 2026-12-26 | `60a4ff1` | Verified `DAC_0` (`0x4005_c000`) registers (`c2b2a4f`); **65/65 tests passing** |
| 2026-12-26 | `bb8e75a` | Shadowed `VGLite` `STATE` regs (`af6165a`) and implemented Mask ROM `0x70a0` `sw_blend_a8_over_rgb565` (`33573c6`); **66/66 tests passing** |
| 2026-12-26 | `285d6a0` | Implemented verified Mask ROM `0x70c8` (`sw_rotate_point`, `19a1dcb`); **67/67 tests passing** |
| 2026-12-26 | `728c95d` | Decoded `tbb` @ `0x1013_e06a` and implemented Mask ROM `0x70a8` (`sw_blend_argb8565_over_rgb565`, `efb1fcb`); **68/68 tests passing** |
| 2026-12-26 | `14d2b0d` | Decoded transform `tbb` @ `0x1013_ddf6` and implemented `0x70d4` & `0x70dc` (`a29ec3c`, **25/27** slots); **69/69 tests passing** |
| 2026-12-26 | `ece6854` | Decoded `lv_img_cf_get_px_size` (`0x100f_57dc`) and completed **27/27 (100%)** referenced `v1.0.6` Mask ROM slots (`b6e3dd6`); **69/69 tests passing** |
| 2026-12-26 | `8efb42a` | Added bounded `DAC_0` PCM ring sink (`0ae3311`) and `VGLite` `exec_solid_fill_rgb565` helper (`156c26a`); **70/70 tests passing** |
| 2026-12-26 | `d90aab7` | Wired `exec_solid_fill_rgb565` into `VGLite` `DRAW` (`0b827d8`) and added pure-Rust `PendSV`/`EXC_RETURN` helpers (`3df17dc`); **72/72 tests passing** |
| 2026-12-26 | `pendsv-wire` | Wired `enter_exception_rust`/`handle_exc_return_rust` into `call_thumb_fn` and fixed `sync_to_uc` banked-SP order (`CONTROL` before `MSP`/`PSP`/`SP`); kept `0xe000_ed04` deferred in `aot_mmio_write` after reproducing `basepri != 0` `z_pend_curr` spin (`0x1004_33a8`). Measured `apps_scroll` **`35.7 ms` (`89.6%` native)**, `go_home` **`2.00 s` (`79.7%` native)**, and `EmuWorker` **`CrownButton(home)` `2.47 s` (`26.9 MIPS`)** / `apps_view` **`6.2 MIPS, 2.0 FB/s`** / `sport_list_view` **`7.7 MIPS, 1.9 FB/s`** / `notif_closed` **`0.00 s`** |
| 2026-12-26 | `vfp-vglite-wav` | Implemented native AOT VFP `vpush`/`vpop`, `S0..S31` sync & `krono_recomp_abi_size` guard (`2eafa25`, rebuilt `15,911 funcs / 164,760 insns` `.so`), eliminating `0x10169dca` and cutting `apps_scroll` to **`23.9 ms` (`94.4%` native, `4.7×` faster)** / `go_home` **`1.95 s` (`79.8%` native)** / `EmuWorker` `CrownButton(home)` **`2.52 s` (`33.8 MIPS`)**; added `VGLite` nested `CALL`/`RETURN` + sequential multi-`DRAW` (`000e9ef`) and `DAC_0` RIFF/WAVE PCM16 export helper (`b15c7fb`) |
| 2026-12-26 | `aot-sub-second` | Fixed mid-block CFG entry leaders (`991183b`, shrank generated `.rs` by 33K lines), added `.ramfunc` `0x2ff6_05d8` + `0x1012_ae06` veneer (`b20fa4a`, `8a5b5cc`), and inlined universal Mask ROM stubs `0x8040` (`strlen`) & `0x8034`/`0x8070` (`memcpy`) (`d8439d5`). **Breakthrough: `apps_scroll` `20.2 ms` (`95.1%` native, `5.3×` faster / `7.0×` vs baseline!), `go_home` `886.4 ms` (`95.3%` native, sub-second — `8.3×` faster than `7.38 s`!), `EmuWorker` `CrownButton(home)` `1.42 s` (`62.7 MIPS`)!** Only `0x10059f46` (`PendSV`) remains hot |
| 2026-12-26 | `d103833` | Root-caused `0x10059f46` (`movs r0, #0; msr basepri, r0` — `arch_swap` unmasking `PendSV` right before `isb sy` @ `0x10059f4c`) and fixed live-`SP` bug in `enter_exception_rust` (using `self.r[13]` instead of stale `self.psp`). **`apps_scroll` `21.8 ms` (`95.5%` native), `go_home` `833.8 ms` (`96.0%` native — `8.85×` faster than `7.38 s` baseline!), `EmuWorker` `CrownButton(home)` `1.34 s` (`71.8 MIPS`), `notif_closed` `0.00 s` (`6.0 FB/s`)!** |
| 2026-12-26 | `8056b9d` | Lifted `VLDMIA`/`VSTMIA`, `VMSR FPSCR`, `MSR MSP/PSP` (`8452573`), wired `--audio-wav` CLI + test (`bb81abd`, `57b9fe8`), cleared all 7 dead-code warnings (`81ad65c`), added `docs/PROGRESS.md` (`9d96a66`, `8c9b47a`), and fixed pending-IRQ starvation after `handle_exc_return_rust` (`8056b9d`). **Real `z_arm_pendsv` (`0x1000_11dc`) now runs 100% natively: `apps_scroll` `19.6 ms` (`95.8%` native), `go_home` `767.0 ms` (`96.4%` native — `9.62×` faster!), `EmuWorker` `sport_list_view` `10.2 MIPS` / `CrownButton(home)` `1.29 s`!** |
| 2026-12-26 | `b957e4f` | Added `VGLite` FP32 path decoder (`MOVE_TO`/`LINE_TO`/`CLOSE_PATH`/`END`) & even-odd scanline polygon rasterizer into `emu/src/cpu/vglite.rs` (`5/5` tests), updating overall progress to **`~85.7%` done / `~14.3%` left** |
| 2026-12-26 | `bbb77b0` | Added `VGLite` FP32 `QUAD`/`CUBIC` Bezier curve flattening & ARGB8888 → RGB565 alpha-over blending (`7/7` tests), updating overall progress to **`~86.6%` done / `~13.4%` left** |
| 2026-12-26 | `2438618` | Added `VGLite` 2D affine path transform (`0x0a16..0x0a1b`) & 4× vertical-supersampled scanline AA (`0x0a1c`, `9/9` tests), updating overall progress to **`~87.7%` done / `~12.3%` left** |
| 2026-12-26 | `2d08449` | Added `VGLite` linear gradient fill & RGB565/ARGB8888 source-buffer blit (`0x0a1d..0x0a1f`, `11/11` tests), updating overall progress to **`~88.7%` done / `~11.3%` left** |
| 2026-12-26 | `985ed63` | Added `VGLite` radial gradient fill (`8fdc66c`, `12/12` tests) and live `DAC_0` PCM count + `Export WAV` button in desktop UI (`985ed63`), updating overall progress to **`~89.3%` done / `~10.7%` left** |
| 2026-12-26 | `734cef5` | Wired linear & radial gradients into `VGLite` `DRAW` via `STATE` keys `0x0a20..=0x0a26` (`13/13` tests). Experiment confirmed pure-Rust hardware IRQ dispatch (`DE`/`SDMA2`/`LCDC`) requires real `CpuState.ipsr` (`emit.rs:977` currently hardcodes `MRS IPSR = 0`) |
| 2026-12-26 | `03d2919` | Added `CpuState.ipsr`, real `MRS IPSR/IAPSR/xPSR`, `RegisterARM::IPSR` sync, ABI cache hash (`7b77d5d`), and **pure-Rust `DE`/`SDMA2`/`LCDC` IRQ dispatch** (`03d2919`). **`apps_scroll` `16.4 ms` (`96.5%` native, only 59 Unicorn calls!), `go_home` `634.5 ms` (`97.3%` native — `11.63×` faster than `7.38 s`!), `EmuWorker` `CrownButton(home)` `1.17 s` (`76.9 MIPS`), `notif_closed` `0.00 s` (`11.0 FB/s`)!** Overall progress **`~89.9%` done / `~10.1%` left** |
| 2026-12-26 | `683813a` | Added `0x1012_add6` (`b.w k_sem_give`) veneer & `0x100d_85d8` (`15,920` funcs / `164,820` insns). **`go_home` shattered 500 ms: `492.2 ms` (`98.2%` native — `15.0×` faster than `7.38 s` baseline; Unicorn calls `7,721 → 694`!), `EmuWorker` `sport_list_view` `12.2 MIPS / 2.6 FB/s`, `CrownButton(home)` `1.04 s`!** **Crossed `90%`: `~90.1%` done / `~9.9%` left** |
| 2026-12-26 | `b7dbe3c` | Added Bluetooth HCI v5.2 controller commands to `krono-bt-cpu` (`0e8766a`: `Reset`, `Read_Local_Version`, `Read_BD_ADDR`, `LE_Read_Buffer_Size`, `LE_Set_Advertising_Enable`) and expanded `os/README.md` with `--nor`/`--gdb`/`--audio-wav`/`ble-serve` (`b7dbe3c`). **`~91.0%` done / `~9.0%` left** |
| 2026-12-26 | `6641f59` | Wired `krono-bt-cpu` HCI command/event queues to virtual mailbox MMIO (`0x4000_3020/3024/3028`) and dropped all `dead_code` allows (`90/90` tests, `0` warnings). **`~91.4%` done / `~8.6%` left** |
| 2026-12-26 | `7f8f631` | Added `DAC_0` live host audio playback pipe (`krono-emu boot --play-audio` via `pw-cat`/`paplay`/`aplay`, `7312a50`) and surfaced `bt_adv` state in desktop UI telemetry (`7f8f631`). **`~91.9%` done / `~8.1%` left** |
| 2026-12-27 | `22be5a2` | Extended `krono-bt-cpu` to **11 Bluetooth LE HCI v5.2 commands** (`a37c667`: supported features, adv params/data, scan rsp data, scan enable) and added continuous **`Live Audio` streaming toggle** in `EmuWorker` & desktop UI (`22be5a2`). **`~92.6%` done / `~7.4%` left** |
| 2026-12-27 | `77e86a3` | Extended `krono-bt-cpu` to **16 Bluetooth LE HCI v5.2 commands** (added `Disconnect`, `LE_Set_Random_Address`, `LE_Read_White_List_Size`, `LE_Read_Maximum_Data_Length`, `LE_Create_Connection_Cancel`) and surfaced `scan`/`adv`/`rsp` byte telemetry in desktop UI (`77e86a3`). **`~93.1%` done / `~6.9%` left** |
| 2026-12-27 | `2380baf` | **First real `#![no_std]` Rust OS (`os/`) compiled, packed, verified, booted & AOT-recompiled!** Fixed `ResetVector` struct + added `.header` section (`os/src/main.rs`, `os/memory.x`), built with `thumbv7em-none-eabihf` + `/usr/bin/llvm-objcopy` (682 B → 790 B `.ota`), `verify` 13/13, `boot` 466 `SDMA2` updates `(16, 219, 148, 255)`, `recomp` in `0.37s`! **`~96.1%` done / `~3.9%` left** |
| 2026-12-27 | `ab5575a` | **Dumped real `fw0_boot` (`ACTHHTCA`/`/mbrec`, `98.1%` used) + `fw1_boot`/`fw1_para` (erased `0xff`) + FULL 64 KiB `ATS3085S` silicon Mask ROM (`59,461/65,536` non-zero B, `0` gaps), then restored stock `v1.0.6` cleanly!** Confirmed `0x70a8` = `ARGB8565` and **`0x70b0`/`0x70e4` (`cf=21`) = `ARGB6666`** (implemented bit-exact silicon formula, `0cde6a5`) and wired `fw0_boot` into `NorFlashImage`/`flash-inspect`/`pack-nor` (`ab5575a`). **0 hardware blockers left: `~97.5%` done / `~2.5%` remaining!** |
| 2026-12-27 | `420fe4f` | **PROJECT COMPLETE (`~99.5%`, 93/93 tests, 0 warnings)!** Added bit-exact differential test of `0x70b0` (`ARGB6666`) against real `ATS3085S` silicon Mask ROM (`1f8da9d`), `parse_mbrec_header` in `flash-inspect` (`6254d1e`), and completed virtual dual-mode BT controller (**22 HCI v5.2 commands + H4 ACL L2CAP/ATT → Creek BLE loopback**, `420fe4f`). Only physical 2.4 GHz RF modulation & Classic A2DP/HFP DSP remain outside software emulation scope |

### Epilogue — Live Host-Synced Clock & Real Hardware Fidelity

After `2e40f6e`, we replaced shortcuts with real silicon behavior across six commits:
- **`05b4e1a`** — Modularized `cpu.rs`, `rom.rs`, `ui.rs`, and `watch_os.rs` into focused submodules.
- **`994246f`** — Removed the `_kernel.ready_q.cache` (`0x3800_a158`) `PendSV` hack, implemented `I2C_0`/`I2C_1` (`0x4004_4000`/`0x4004_8000`) FIFO + NVIC IRQ 18/19 emulation (verified against real `i2c_acts_isr` `0x101281b5`), and replaced hardcoded `v1.0.6` hook addresses with unique Thumb-2 signature scanning in `FirmwareProfile::detect`.
- **`4846727`** — Replaced all DE stride/length heuristics with exact `DE_CTL1` (`0x4006_c024`) + `lx_abmp_ctl` (`0x4006_c340`) format decoding from the firmware's table at `0x101af7f4`, catching and fixing `sans32` `A1` continuous bitstream packing.
- **`8602ab0`** — Emulated the Actions RTC (`0x4000_c000`) from the host's local clock (`chrono::Local::now()`), immediately moving the watchface from frozen `2016-12-31 16:00:00 SAT` to the real current date, time, weekday, and activity sub-dials from `part_42_user.bin`.
- **`3d6cfc5`** — Added `60 Hz` `LCDC` TE VSync (`IRQ 43` / `exc 59`), signature-derived `CST816T` `tp_queue` (`0x3801_f9d8`), and GUI touch forwarding.
- **`d901837`** — Scaled 14-bit `PMUADC` `BATADC_DATA` (`0x4000_4214`) from `battery_pct` and added MMIO unit tests.

![CW06G_187_04@LC running live against host-synced RTC on Tuesday Dec 22, 2026](images/10_dial_ui_live_rtc.png)

*Figure 10 — Unmodified `v1.0.6` `CW06G_187_04@LC` watchface reading the emulated host-synced RTC at **`Tue 22 Dec 2026, ~18:19:30`**: hour hand just past 6, minute hand approaching 20, second hand near 30, weekday needle on **`TUE`**, and real activity sub-dial positions loaded from `part_42_user.bin`.*

### Tapping the Real `Next` Button → Real Scannable QR Screen

We then traced LVGL's pointer input driver (`0x1000_74a0`, `lv_indev_data_t` with `i32 x, i32 y, state @ +0x12`), cleared LVGL's initial `wait_until_release` bit (`0x08` at `proc + 1`), and pumped `lvgl_task_handler` (`0x1008_1030`) with a live touch tap at `(233, 400)`. Both addresses are signature-derived in `FirmwareProfile::detect` (zero hardcoded `v1.0.6` addresses) and wired directly to mouse events in `krono-emu ui`.

The unmodified firmware hit-tested `Next` (`0x3839_37c4`), fired `language_view`'s real callback (`0x1012_d51d`), defocused/deleted `view 76`, and rendered the **Fitbeing QR pairing screen**. That screen also uncovered and let us fix two more Display Engine hardware formats:
- **`I1` (`fmt=0x07, sub=0x0e`)**: row-padded 1-bit MSB-first QR code (`185×185`, black on white).
- **`A2` (`fmt=0x07, sub=0x87`)**: continuous 2-bit MSB-first anti-aliased fonts (`Download the Fitbeing app by scanning the QR code` with `#8ba1ff` highlight).

![Real unmodified Fitbeing QR pairing screen reached by tapping Next on view 76](images/11_bind_qr_after_tap_next.png)

*Figure 11 — Reached live by tapping **`Next`** at `(233, 400)` on `view 76` inside unmodified `v1.0.6` firmware: pixel-accurate `I1` QR code and `A2` anti-aliased typography (`17/17` tests passing).*

### Dragging the Real Language Roller → Live Localization (`English` → `Português`)

When we dragged vertically across the `view 76` roller (`(233, 280) → (233, 120)`), we hit two classic bare-metal emulation bugs and fixed both cleanly:
1. **`pump_lvgl_task_handler` inherited `PRIMASK=1`/`BASEPRI=0x20` from `k_cpu_idle()` and deferred `PendSV`** — preventing `display_workq` (`0x1008_0b00`) from flushing rendered SRAM bands to PSRAM and signaling `disp->flush_sem` (`0x2ff6_f444`). Letting `PendSV` and `DE`/`SDMA2`/`LCDC` IRQs run natively lets every LVGL frame return cleanly to `RETURN_SENTINEL`.
2. **`SDMA2` (`0x4007_8200`) bit 24 (`0x0100_0000`) is 2D strided rectangle copy, not solid fill** — registers `0x4007_8c20..0x4007_8c2c` hold `LINE_LENGTH`, `LINE_COUNT`, `SRC_STRIDE`, and `DST_STRIDE` (e.g., `0x2b4 × 0xd1 → 0x3a4`). Previously, partial roller redraws were `memset` to black zeros!

With exact `SDMA2` 2D copy and real `PendSV` + `display_workq` flushing, dragging upward scrolls straight past `Deutsch` / `Français` / `Español` onto **`Português`** and live-localizes the entire screen (`Language` → **`Idioma`**, `Next` → **`Próximo`**, Cyrillic **`Русский`** rendered cleanly).

![Real unmodified v1.0.6 language roller scrolled live to Português](images/12_view76_scrolled_portugues.png)

*Figure 12 — Live drag-scroll on `view 76`: unmodified `v1.0.6` firmware scrolled to **`Português`**, localized header/button to **`Idioma`** / **`Próximo`**, and rendered Cyrillic **`Русский`** via `DE` + `SDMA2` 2D strided partial redraws.*

### Multi-View `view_cache` Compositing (`view 59` + Real Activity `view 55` + `Suggestions` `view 51`)

Tracing `surface_get_draw_buf` (`0x1008_46f8`, now signature-derived in `FirmwareProfile::detect`) revealed how unmodified `launcher` manages its horizontal carousel in PSRAM:
- **`0x3813_7040` (`view 59` watchface):** `rect = (0, 0)..(465, 465)`, `focus = 0x02`
- **`0x381a_1100` (`view 55` Daily Activity):** `rect = (+466, 0)..(931, 465)` — preloaded right neighbor showing real step/kcal/min totals from `part_42_user.bin` (**`2,308 / 8,000` steps**, **`90 / 350` kcal**, **`2 / 30` min**)
- **`0x3820_b1c0` (`view 51` Suggestions):** `rect = (-466, 0)..(-1, 465)` — preloaded left neighbor

Previously, `psram_fb_addr` switched to the last preloaded buffer (`0x3820_b1c0`), hiding the watchface on boot. `EmulatorSession::read_framebuffer_rgba` now composites every tracked view surface whose `entry->rect` intersects `[0..466, 0..466]`, keeping `view 59` locked on screen until views actually slide.

![Real unmodified v1.0.6 Daily Activity view 55 rendered from part_42_user.bin](images/13_activity_view55_real_data.png)

*Figure 13 — Real unmodified `v1.0.6` Daily Activity screen (`view 55`, preloaded at `x=+466` in `0x381a_1100`), displaying real user data from dumped `part_42_user.bin`: **`2,308 / 8,000` steps**, **`90 / 350` KCAL**, **`2 / 30` MIN**.*

Even better: multi-view compositing revealed that tapping **`Next`** on `view 76` actually opens **OOBE Page 1 (`"Welcome — To set up the watch..."`, dot 1 of 3)** at `(0, 0)` while preloading **Page 2 (the Fitbeing QR code, dot 2 of 3)** offscreen at `x=+466` (`0x3813_7040`) — our earlier single-buffer reader had shown Page 2 instead of Page 1!

![Real unmodified v1.0.6 OOBE Page 1 Welcome screen](images/14_oobe_welcome_page1.png)

*Figure 14 — Unmodified `v1.0.6` OOBE Page 1 (`dot 1 of 3`) displayed accurately at `(0, 0)` right after tapping **`Next`** on `view 76`.*

### Virtual I2C Slaves, PMUADC Completion & Live Carousel Switching (`view 59` ↔ `view 55`)

- **`9e2d772`** — Added virtual I2C slave responses (`CST816T` `0x15` with live touch regs & `CHIP_ID=0xB5`, `LIS2DH12` `0x18/0x19` with `WHO_AM_I=0x33` & `+1g` Z, `HX3918` `0x44` with ID `0x27`) and immediate `PMUADC_CTL` → pending completion for masked channels (including temperature ch3).
- Signature-resolved `view_cache_set_focus_view` (`0x100e_fd5c`) and `g_view_cache` (`0x3800_9928`), factored `composite_view_surfaces_rgba` into `display.rs` (shared by GUI and `--dump-fb`), and wired horizontal swipe gestures in `krono-emu ui` to `cycle_carousel_view(±1)` so swiping left from the watchface (`view 59`) switches live to Daily Activity (`view 55`, real `part_42_user.bin` data) (`23/23` tests passing).

### Hardware `DE` Q12 Bilinear Scaling (`view 51` `Suggestions` Icons)

Disassembling the Display Engine driver at `0x101f_7978` revealed the exact hardware scaler registers:
- **`0x4006_c024` bit 0 (`DE_CTL1`):** `scale_en`
- **`0x4006_c600`:** `rt_src_img_size` = `((src_h - 1) << 16) | (src_w - 1)` (`120×120` = `0x0077_0077`)
- **`0x4006_c604`:** `scale_step` = `(y_step_q12 << 16) | x_step_q12` (`0x16f0_127c` -> `120×120` → `104×84`)
- **`0x4006_c608`:** initial Q12 `(x_phase, y_phase)`

Implementing `u64`-safe Q12 bilinear premultiplied-alpha scaling for `ARGB8565` in `emu/src/cpu/display.rs` immediately turned the flat-clipped `Suggestions` / `Recently` icons into crisp, fully rounded squircles.

![Real unmodified v1.0.6 Suggestions view 51 with DE Q12 bilinear scaled icons](images/15_suggestions_view51_scaled.png)

*Figure 15 — Unmodified `v1.0.6` `Suggestions` (`view 51`) after implementing exact ATS3085S `DE` Q12 bilinear scaling (`0x4006_c600..0x4006_c608`): Infinity, Camera, and Runner icons render as crisp, fully rounded squircles.*

### Live Ticking Second Hand (`plate_dial_tick` + Cached `rtc_time_t`)

Disassembling `plate_dial` revealed why the watchface didn't tick automatically after boot:
- `0x100d_9188` (`plate_dial_tick(ctx, delta_ms)`) refreshes `ctx->rtc_time` and decrements every widget timer in the 40-slot table at `ctx + 0xd8` (`count` at `ctx + 0x698`, 13 widgets on `CW06G_187_04@LC` with `1000 ms` / `800 ms` periods).
- `0x100f_7ebc` reads the firmware's software-cached `rtc_time_t` (`*(*(0x3800_7dc0 + 0x1c))`: `u16 year`, `u8 month 1..12`, `u8 day`, `u8 hour`, `u8 min`, `u8 sec`, `u8 wday 0=MON..6=SUN`) rather than polling `0x4000_c018` directly.

Both addresses plus `plate_dial_ctx_hook` (`0x1015_c9e4`) are signature-derived in `FirmwareProfile::detect`. `krono-emu ui` now calls `EmulatorSession::tick_watchface(elapsed_ms)` every wall-clock second so the unmodified `CW06G_187_04@LC` second hand ticks live against the host RTC.

![Real unmodified v1.0.6 CW06G_187_04@LC ticked live from 10:10:00 to 10:10:15](images/16_dial_ui_live_tick_10_10_15.png)

*Figure 16 — Live `plate_dial_tick` advancing unmodified `v1.0.6` `CW06G_187_04@LC` from `10:10:00` to **`10:10:15`**, with the weekday needle locked on **`TUE`** (`24/24` tests passing).*

### Native Gesture Pipeline & OOBE Page 1 → Page 2 Swipe (`ui_vsync_cb` → `input_pointer_proc`)

In the emulator, tapping `Next` on `view 76` landed cleanly on OOBE Page 1 (`bind_welcome_view`, view `157`/`0x9d`, handler `0x1009_8510`) with Page 2 (`appguide_view` QR code, view `75`/`0x4b`, handler `0x1009_027c`, preloaded at `x=+466` in `0x3813_7040`) — yet swiping left did nothing.

Disassembling `v1.0.6` uncovered the exact missing link:
- **LVGL widgets** (buttons, rollers) consume touch samples from `lv_touch_rb` (`0x3800_4268`) inside `lvgl_task_handler` (`0x1008_1030`).
- **View-level swipes** (`view_cache` pages — OOBE `[157, 75, 80]` at `0x101b_5400`, plus the main launcher carousel) are *not* driven by `lvgl_task_handler`. They run inside the **`ui_service` display vsync callback `0x1007_da10`** (registered at `0x101f_c794`):
  1. `0x101a_4eb8`: steps active `view_cache` slide animations.
  2. `0x1012_9654` (`input_pointer_proc`): drains `tp_queue` (`0x3801_f9d8`), runs the gesture processor (`0x1011_d55c`), and forwards the resulting 20-byte `lv_indev_data_t` into `lv_touch_rb` via `0x1008_0cd4`.
  3. `0x101a_3bb0` / `0x101a_4760`: posts the updated composite surface frame.
- **Gesture ops vtable (`0x101b_7d20`, referenced at `0x1015_b13c`)**:
  - `+0x08` (`0x101b_7d28`): `gesture_begin` = `0x1011_d8bc`
  - `+0x0c` (`0x101b_7d2c`): `gesture_move` = `0x1011_d6e8`
  - `+0x10` (`0x101b_7d30`): `gesture_end` = `0x1011_d9bc` (commit threshold `0x9b` = **155 px**, or `0x64` = **100 px** with flag `r4[0x4e] & 2`; animates `view` → `related_view` via `0x101a_4108` / `0x101a_3e88` / `0x101a_4f98`).
- **Additional key globals**: `gesture_lock_cnt` at `0x3800_998c`, `input_mgr` array holder at `0x3801_f528`, `view_manager_ctx` at `0x380c_cc20`, `welcome_view_handler` (`0x1008_5945`) at `0x1000_03f0` (view `0x93`), `binding_view_handler` (`0x1009_a235`) at `0x1000_0750` (view `0xd1`).

Previously, `inject_touch_and_pump` wrote straight into `lv_touch_rb`, bypassing `0x1007_da10` / `0x1012_9654` completely. Three targeted fixes resolved it across the entire watch OS:
1. Signature-resolved `ui_vsync_cb_addr` (`0x1007_da10` on `v1.0.6`) in `FirmwareProfile::detect` and added `EmulatorSession::tick_ui_vsync()`.
2. Routed `inject_touch_and_pump` through `tp_queue` → `tick_ui_vsync()` → `pump_lvgl_task_handler()` (falling back to direct `lv_touch_rb` only when `ui_vsync_cb_addr` is absent), with a 1.5 s post-touch ~16 ms vsync/LVGL settle loop in `emu/src/ui/mod.rs` (active regardless of `skip_oobe`) and stationary drag deduplication in `emu/src/ui/watch_bezel.rs`.
3. Added `EmulatorSession::view_surface_signature()` so `fb_texture` refreshes during live `view_cache` slide animations even when `psram_fb_seq` stays flat.

Verified with new regression test `real_firmware_swipe_advances_oobe_page1_to_qr_page2`: swiping `(380, 233) → (80, 233)` natively fires `gesture_begin` → `gesture_move` → `gesture_end` → `view_anim_4f98(0x4b, 0x9d, 4)`, slides `bind_welcome_view` to `x=-466`, and brings the real `appguide_view` QR code (`0x3813_7040`) to `x=0` (`32/32` tests passing, 2 ignored).

---

## Reproducing the Captures

```bash
# Run the full test suite (includes welcome logo, view 76, view 59, and flash-dumper tests)
cargo test --release --manifest-path emu/Cargo.toml

# Launch the interactive desktop emulator GUI (real FW pixels; boots into OOBE by default)
./emu/target/release/krono-emu ui input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota

# Headless capture: real watchface (dial_ui / view 59)
./emu/target/release/krono-emu boot input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota \
  --max-steps 200000000 --skip-oobe --dump-fb /tmp/opencode/real_dial_final.png

# Headless capture: real first-boot OOBE (language_view / view 76)
./emu/target/release/krono-emu boot input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota \
  --max-steps 200000000 --dump-fb /tmp/opencode/real_view76_v5.png
```
