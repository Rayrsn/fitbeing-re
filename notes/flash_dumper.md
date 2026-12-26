# v1.0.6 BLE Flash-Dumper Firmware Patch

Minimal in-place patch to stock Zeblaze Btalk 3 GPS (`ATS3085S` / HW ID `4058`) firmware `cps02_bymm01_v1.0.6_2025102410.ota` that repurposes `CMD 0x0020` (`protocol_log_tran_operate`) to stream the in-RAM partition table and external SPI NOR partitions over BLE.

- **Patcher:** [scripts/build_flash_dumper_ota.py](../scripts/build_flash_dumper_ota.py)
- **OTA Flasher:** [scripts/ble_ota_flash.py](../scripts/ble_ota_flash.py)
- **Receiver:** [scripts/ble_dump_flash.py](../scripts/ble_dump_flash.py)
- **Emulator tests:** [emu/src/cpu/tests.rs](../emu/src/cpu/tests.rs) (`flash_dump_worker_*`)
- **Output (gitignored):** `input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota`

> **Status:** Verified on real Zeblaze Btalk 3 GPS hardware (`F4:4E:FD:A2:F2:6F`). All 13 dumpable partitions (**16,764,928 B / 15.99 MiB**) were dumped with 0 sequence gaps (`fw0_sys` matched the flashed XIP payload bit-for-bit across all 2,095,692 bytes), and stock `cps02_bymm01_v1.0.6_2025102410.ota` was restored afterward.

## Byte-Level Diff vs Stock `v1.0.6`

- Total image size: **2,095,800 bytes** (unchanged)
- Differing bytes: **Patch A (5 bytes) + Patch B (204-byte slot) + CRCs (8 bytes)** (all other bytes—bootloader, Zephyr kernel, BLE stack, OTA updater, UI, sensors—are identical to stock)
- Trade-off: `CMD 0x0020` no longer pulls stock firmware logs (`cw01.log`); it dumps the partition table or external SPI NOR partitions instead.

### 1. Recomputed IEEE CRC-32 Checksums (8 bytes)

| Field | File Offset | Stock | Patched (v2) |
|---|---|---|---|
| Outer CRC-32 (`file[0x2c:]`) | `0x000004` | `0x23385321` | `0x482d9097` |
| Inner CRC-32 (`file[0x6c:]`) | `0x000038` | `0xdba22700` | `0x90774346` |

### 2. Patch A — `file_tran_port_log_operate` @ `0x1003dc2c` (5 changed bytes)

Keeps `log_operate == 1` as **Stop** (branch at `0x1003dc36`) and forwards `0` or `>= 2` via `ctx+0x1c` as the worker's 3rd argument (`r2`):

| Virtual Addr | File Offset | Stock | Patched | Effect |
|---|---|---|---|---|
| `0x1003dc38` | `0x03dca4` | `cbnz r1, 0x1003dc78` (`f1 b9`) | `mov r4, r1` (`0c 46`) | Keep `op = 0` or `op >= 2` instead of returning early |
| `0x1003dc54` | `0x03dcc0` | `subs r0, #2` (`02 38`) | `nop` (`00 bf`) | Stop clobbering `op` |
| `0x1003dc56` | `0x03dcc2` | `str r0, [r5, #0x1c]` (`e8 61`) | `str r4, [r5, #0x1c]` (`ec 61`) | Pass `log_operate` as worker arg `r2` |

*(Only the low byte of `0x1003dc56` changes: `e8` → `ec`.)*

### 3. Patch B — `flash_dump_worker` @ `0x1005c250..0x1005c31c` (204-byte slot)

Standalone Thumb-2 C function compiled with `clang --target=thumbv7em-none-eabihf -mcpu=cortex-m4 -mthumb -Oz -fomit-frame-pointer -fno-builtin -ffreestanding -fno-pic -fno-pie -mno-unaligned-access -fno-unwind-tables -fno-asynchronous-unwind-tables` and linked at `0x1005c250` with `ld.lld` (direct `bl` calls to `partition_get_by_id=0x100f1391`, `log_ringbuf_is_empty=0x1005f749`, `os_sleep=0x10039e47`). The adjacent function at `0x1005c31c` is preserved untouched.

- **v2 backpressure fix:** v1 stalled after ~41–51 chunks (~10–12 KiB) because the stock BLE notify ring buffer (`0x38094588`, `0x2850` = 40 × `0x102`-byte slots) filled faster than BLE drained it. v2 polls `log_ringbuf_is_empty()` (`0x1005f748`) and calls `os_sleep(10)` (`0x10039e46`) after each chunk, keeping at most 1 chunk in flight (~4–5 KiB/s awake, zero stalls, zero gaps).

Worker ABI (called by stock trampoline `0x1004e3d0` via `0x10039fa0`):
- `r0 = upload_cb` (`0x1004ef75`, returns nonzero on success)
- `r1 = ctx`
- `r2 = op`

Behavior:
- **`op == 0`**: streams `0x300` bytes of `g_part_table` (`*(uint32_t*)0x3801c9c4`) in ≤240-byte chunks (`240 + 240 + 240 + 48`).
- **`op >= 2`**: resolves partition `op` via stock `partition_get_by_id` (`0x100f1390`), reads `nor_offset = part[3]` (`+0x0c`) and `size = part[4]` (`+0x10`) through `dev = *(uint32_t*)0x38012af4` → `api = *(dev + 8)` → `read_fn = *(api + 0)`, and streams ≤240-byte chunks using a stack buffer.
- **Abort**: returning `0` from `upload_cb` (e.g., after sending Stop `op = 1`, which clears `*(uint8_t*)0x38007b24`) aborts immediately with `-4`.

Return codes (sent in the `0xDC` end frame by `0x1004ef10`):

| Code | Hex | Meaning |
|---:|---|---|
| `0` | `0x00000000` | Success |
| `-2` | `0xfffffffe` | Missing `g_part_table` or partition ID |
| `-4` | `0xfffffffc` | Upload callback returned `0` (aborted) |
| `-5` | `0xfffffffb` | SPI NOR read error |
| `-19` | `0xffffffed` | `spi_flash` device pointer is NULL |
| `-22` | `0xffffffea` | NULL upload callback |

## Wire Protocol (`CMD 0x0020`, `0xDB`, `0xDC`)

- **Request (`CMD 0x0020`, `protocol_log_tran_operate`):** descriptor at `0x101c8900` defines a single field (`log_operate`, field 1, offset `+0x0c`). `protobuf-c` decodes it as a raw varint without enum value validation (`tbb` case `0x0d` @ `0x100c91b4`), so `pb_field_varint(1, op)` works for `0`, `1`, and any partition ID `>= 2`.
- **Notifications on RX (`00000002-0000-1000-8000-00805f9b34fb`):** `0x100d2040` / `0x100d2098` enqueue packets with a 2-byte LE length prefix in ring buffer `0x38094588`; `0x100c86bc` pops and strips that 2-byte prefix before calling GATT notify (`0x100c87a4`). On the wire:
  - Data chunk: `[0xDB][seq][payload...]` (up to 240 payload bytes)
  - End frame: `[0xDC][seq][err_i32_le]` (6 bytes)
- **Partition lookup note:** `0x1003b24c` accepts an entry when `(entry.flags & 0x0f)` matches the active mirror slot OR equals `0x0f` (non-mirrored/shared).

## Verification in `krono-emu`

```bash
# Phase 1: OTA container, CRCs, dev_id, vector table, virtual A/B staging (13/13 PASS)
./emu/target/release/krono-emu verify input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota

# Phase 2: boot parity against stock v1.0.6 (matches through [GPU] power on; stops at same 7,230,680 steps)
./emu/target/release/krono-emu boot input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota --max-steps 10000000

# Native desktop GUI
./emu/target/release/krono-emu ui input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota

# Isolated worker smoke test (null upload_cb -> R0=0xffffffea / -22)
./emu/target/release/krono-emu call input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota --addr 0x1005c251 --args 0,0,0

# Unicorn unit tests (op=0, op=10 via real partition_get_by_id, all error paths, Patch A bytes)
cargo test --release --manifest-path emu/Cargo.toml flash_dump_worker
```

## Receiver Usage (After Flashing Patched Firmware)

```bash
# Build the patched OTA (same length as stock, CRCs recomputed)
python3 scripts/build_flash_dumper_ota.py

# Dry-run TX frames without connecting
python3 scripts/ble_dump_flash.py --part-table --dry-run
python3 scripts/ble_dump_flash.py --part 10 --dry-run

# Dump partition table (op=0) and parse entries
python3 scripts/ble_dump_flash.py --part-table --out captures/part_table.bin

# Dump a partition by ID from the table (op >= 2)
python3 scripts/ble_dump_flash.py --part 10 --out captures/part_10.bin

# Re-flash stock once finished:
python3 scripts/ble_ota_flash.py input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota --apply
```

## Real 16 MiB SPI NOR Partition Table (`ACPT`, Dumped from Hardware)

Header: `414350540101e8021000180000000000` (all active partitions are mirror `0` or shared `0x0f`).

| ID | Name | Type | Flags | NOR Offset | Size | Contents / Dump Status |
|---:|---|---:|---|---:|---:|---|
| 1 | `fw0_boot` | 1 | `0x00` | `0x00000000` | 4 KiB | not dumpable (`op=1` is Stop) |
| 2 | `fw0_para` | 6 | `0x00` | `0x00001000` | 4 KiB | `ACPT` partition table (`0b0f58445503`) |
| 1 | `fw1_boot` | 1 | `0x01` | `0x00002000` | 4 KiB | mirror 1 boot |
| 2 | `fw1_para` | 6 | `0x01` | `0x00003000` | 4 KiB | mirror 1 params |
| 3 | `fw0_rec` | 3 | `0x00` | `0x00004000` | 128 KiB | `ACTH` recovery bootloader (`95c755ddfd68`) |
| 4 | `fw0_sys` | 2 | `0x00` | `0x00024000` | 2,112 KiB | Active Zephyr XIP (`ca0f1731fe78`, exact match to flashed OTA) |
| 5 | `fw0_sdfs` | 4 | `0x00` | `0x00234000` | 40 KiB | `SDFS`, 9 files (`43d588c8ab12`) |
| 6 | `nvram_fa` | 4 | `0x0f` | `0x0023e000` | 4 KiB | `NVSR` factory NVRAM 1 (`46ac52ade260`) |
| 7 | `nvram_fa` | 4 | `0x0f` | `0x0023f000` | 8 KiB | `NVSR` factory NVRAM 2 (`e38f9165b650`) |
| 8 | `nvram_us` | 4 | `0x0f` | `0x00241000` | 8 KiB | User NVRAM (`b6942aa80423`) |
| 20 | `sdfs_k` | 4 | `0x00` | `0x00243000` | 512 KiB | `SDFS`, 20 files: `logo.sty`, `logo.res`, `admusic.dsp`, `*.act` (`9d7d4274dc64`) |
| 10 | `res_a` | 4 | `0x00` | `0x002c3000` | 2,612 KiB | `SDFS`, 15 files: `bt_watch.sty`, `bt_watch.res`, 13 languages (`9b6905a08dfc`) |
| 11 | `res_ext` | 4 | `0x00` | `0x00550000` | 192 KiB | `SDFS`, 4 files: `bt_watch.*`, `bt_ext.*` (`9853cd831316`) |
| 12 | `font` | 4 | `0x00` | `0x00580000` | 2,816 KiB | `SDFS`, 23 fonts: `sans16..52`, `num16..160` (`5a40ec88aefa`) |
| 40 | `udisk` | 4 | `0x00` | `0x00840000` | 3,072 KiB | `PTFS` filesystem, 2.69 MB used (`1b2708972654`) |
| 42 | `user` | 4 | `0x00` | `0x00b40000` | 4,864 KiB | User data, 3.10 MB non-`0xFF` (`761fc60439bd`) |

> Hardware notes: BlueZ delivered duplicate `PropertiesChanged` notifications for every packet (`ble_dump_flash.py` deduplicates identical consecutive `(seq, payload)` frames), and the watch occasionally omits the final 6-byte `0xDC` end frame (handled via `--expected-size`).

