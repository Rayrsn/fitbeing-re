#!/usr/bin/env python3
"""Build the minimal-risk BLE SPI-NOR flash-dumper OTA for Btalk 3 GPS v1.0.6.

Takes the stock `cps02_bymm01_v1.0.6_2025102410.ota` image and applies two
surgical in-place patches inside the XIP `zephyr.bin` payload:

  Patch A — file_tran_port_log_operate (0x1003dc2c):
    * 0x1003dc38: cbnz r1, +0x3c  -> mov r4, r1
      (keep log_operate == 1 as Stop; save 0 / >= 2 into r4 and start worker)
    * 0x1003dc54: subs r0, #2     -> nop
    * 0x1003dc56: str r0, [r5,#0x1c] -> str r4, [r5,#0x1c]
      (pass log_operate as the third argument to 0x1005c250)

  Patch B — replace 0x1005c250..0x1005c31c (204 bytes, NEVER 0x1005c31c):
    * op == 0: stream 0x300 bytes from *(u32*)0x3801c9c4 (g_part_table)
      in <= 240-byte chunks via upload_cb(ctx, buf, len).
    * op >= 2: resolve partition id == op via 0x100f1390, read
      [nor_offset .. nor_offset + size] through the spi_flash device at
      *(u32*)0x38012af4 (api->read at dev+8 -> api+0) and stream chunks.
    * Backpressure: after each chunk, wait until the 40-slot stock BLE notify
      ring buffer (0x38094588) drains via log_ringbuf_is_empty (0x1005f748),
      sleeping os_sleep(10ms) (0x10039e46) between polls so large partitions
      cannot overflow the ring buffer (which stalled v1 at ~41-51 chunks).
    * Abort immediately (-4) when upload_cb returns 0.
    * Return 0 -> stock 0x1004e3ec sends the 0xDC end packet with err=0.

Only the inner IEEE CRC-32 at 0x0038 and outer IEEE CRC-32 at 0x0004 are
recomputed. Image length and every other byte stay identical.
"""

from __future__ import annotations

import argparse
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

XIP_FILE_OFFSET = 0x6C
XIP_BASE = 0x1000_0000
PATCH_A_VA = 0x1003DC2C
WORKER_VA = 0x1005C250
WORKER_END_VA = 0x1005C31C
WORKER_MAX_BYTES = WORKER_END_VA - WORKER_VA  # 0xcc = 204

INNER_CRC_OFFSET = 0x38
OUTER_CRC_OFFSET = 0x04
INNER_CRC_DATA_OFFSET = 0x6C
OUTER_CRC_DATA_OFFSET = 0x2C

EXPECTED_SIZE = 2_095_800
EXPECTED_DEV_ID = 4058

# Byte-level stock expectations: (VA, stock_bytes, replacement_bytes, label)
PATCH_A = [
    (0x1003DC38, bytes.fromhex("f1 b9"), bytes.fromhex("0c 46"), "cbnz r1 -> mov r4, r1"),
    (0x1003DC54, bytes.fromhex("02 38"), bytes.fromhex("00 bf"), "subs r0, #2 -> nop"),
    (0x1003DC56, bytes.fromhex("e8 61"), bytes.fromhex("ec 61"), "str r0 -> str r4, [r5,#0x1c]"),
]

WORKER_C = r"""
#include <stdint.h>

extern const uint32_t *partition_get_by_id(uint32_t part_id);
extern uint32_t log_ringbuf_is_empty(void);
extern void os_sleep(uint32_t ms);

int flash_dump_worker(
    uint32_t (*upload_cb)(void *ctx, const void *buf, uint32_t len),
    void *ctx,
    uint32_t op
) {
    if (!upload_cb) return -22;
    const uint8_t *p = 0;
    const uint32_t *dev = 0;
    int (*read_fn)(const void *, uint32_t, void *, uint32_t) = 0;
    uint32_t off = 0, rem = 0x300u;
    if (!op) {
        p = *(const uint8_t *const *)0x3801c9c4u;
        if (!p) return -2;
    } else {
        const uint32_t *part = partition_get_by_id(op);
        if (!part) return -2;
        off = part[3];
        rem = part[4];
        dev = *(const uint32_t *const *)0x38012af4u;
        if (!dev) return -19;
        read_fn = (int (*)(const void *, uint32_t, void *, uint32_t))((const uint32_t *)dev[2])[0];
    }
    uint8_t buf[240];
    while (rem) {
        uint32_t n = rem > 240u ? 240u : rem;
        const void *src = p;
        if (dev) {
            if (read_fn(dev, off, buf, n)) return -5;
            src = buf;
            off += n;
        } else {
            p += n;
        }
        if (!upload_cb(ctx, src, n)) return -4;
        while (!log_ringbuf_is_empty()) os_sleep(10u);
        rem -= n;
    }
    return 0;
}
"""

WORKER_LD = f"""
ENTRY(flash_dump_worker)
SECTIONS {{
  . = 0x{WORKER_VA:08x};
  .text : {{ *(.text*) }}
  /DISCARD/ : {{ *(.ARM.*) *(.comment) *(.note*) }}
}}
"""


def va_to_file_offset(va: int) -> int:
    return XIP_FILE_OFFSET + (va - XIP_BASE)


def compile_worker(tmpdir: Path) -> bytes:
    """Compile and link WORKER_C at 0x1005c250 as a raw Thumb-2 .text <= 204 bytes."""
    clang = shutil.which("clang")
    lld = shutil.which("ld.lld")
    objcopy = shutil.which("llvm-objcopy")
    readelf = shutil.which("llvm-readelf")
    nm = shutil.which("llvm-nm")
    if not all([clang, lld, objcopy, readelf, nm]):
        missing = [
            n
            for n, p in [
                ("clang", clang),
                ("ld.lld", lld),
                ("llvm-objcopy", objcopy),
                ("llvm-readelf", readelf),
                ("llvm-nm", nm),
            ]
            if not p
        ]
        raise SystemExit(f"missing required LLVM tool(s): {', '.join(missing)}")

    c_path = tmpdir / "flash_dump_worker.c"
    o_path = tmpdir / "flash_dump_worker.o"
    ld_path = tmpdir / "flash_dump_worker.ld"
    elf_path = tmpdir / "flash_dump_worker.elf"
    bin_path = tmpdir / "flash_dump_worker.text.bin"
    c_path.write_text(WORKER_C, encoding="utf-8")
    ld_path.write_text(WORKER_LD, encoding="utf-8")

    subprocess.run(
        [
            clang,
            "--target=thumbv7em-none-eabihf",
            "-mcpu=cortex-m4",
            "-mthumb",
            "-Oz",
            "-fomit-frame-pointer",
            "-fno-builtin",
            "-ffreestanding",
            "-fno-pic",
            "-fno-pie",
            "-mno-unaligned-access",
            "-fno-unwind-tables",
            "-fno-asynchronous-unwind-tables",
            "-c",
            str(c_path),
            "-o",
            str(o_path),
        ],
        check=True,
    )

    subprocess.run(
        [
            lld,
            "-T",
            str(ld_path),
            "--defsym=partition_get_by_id=0x100f1391",
            "--defsym=log_ringbuf_is_empty=0x1005f749",
            "--defsym=os_sleep=0x10039e47",
            str(o_path),
            "-o",
            str(elf_path),
        ],
        check=True,
    )

    undef = subprocess.run([nm, "-u", str(elf_path)], capture_output=True, text=True, check=True).stdout.strip()
    if undef:
        raise SystemExit(f"linked worker has undefined symbols:\n{undef}")

    relocs = subprocess.run([readelf, "-r", str(elf_path)], capture_output=True, text=True, check=True).stdout
    if "Relocation section" in relocs:
        raise SystemExit(f"linked worker unexpectedly contains relocations:\n{relocs}")

    subprocess.run([objcopy, "-O", "binary", "--only-section=.text", str(elf_path), str(bin_path)], check=True)
    code = bin_path.read_bytes()
    if len(code) > WORKER_MAX_BYTES:
        raise SystemExit(f"worker code too large: {len(code)} > {WORKER_MAX_BYTES} bytes")
    if len(code) % 2 != 0:
        raise SystemExit(f"worker code has odd size {len(code)} (not Thumb-2 aligned)")
    # Pad remaining space up to 0x1005c31c with Thumb NOP (0xbf00 little-endian).
    code = code + bytes.fromhex("00 bf") * ((WORKER_MAX_BYTES - len(code)) // 2)
    assert len(code) == WORKER_MAX_BYTES
    return code


def build(input_path: Path, output_path: Path, verbose: bool = True) -> None:
    raw = bytearray(input_path.read_bytes())
    if len(raw) != EXPECTED_SIZE:
        raise SystemExit(f"unexpected OTA size: {len(raw)} != {EXPECTED_SIZE}")
    if struct.unpack_from("<I", raw, 0)[0] != 0xDEEBEEFA:
        raise SystemExit("outer magic mismatch")
    if struct.unpack_from("<I", raw, 0x10)[0] != EXPECTED_DEV_ID:
        raise SystemExit("dev_id mismatch (expected 4058)")
    if struct.unpack_from("<I", raw, 0x2C)[0] != 0xA578875A:
        raise SystemExit("inner Actions magic mismatch")
    stock_inner = struct.unpack_from("<I", raw, INNER_CRC_OFFSET)[0]
    stock_outer = struct.unpack_from("<I", raw, OUTER_CRC_OFFSET)[0]
    calc_inner = zlib.crc32(bytes(raw[INNER_CRC_DATA_OFFSET:])) & 0xFFFFFFFF
    calc_outer = zlib.crc32(bytes(raw[OUTER_CRC_DATA_OFFSET:])) & 0xFFFFFFFF
    if stock_inner != calc_inner or stock_outer != calc_outer:
        raise SystemExit(
            f"stock CRC mismatch: inner field=0x{stock_inner:08x} calc=0x{calc_inner:08x}, "
            f"outer field=0x{stock_outer:08x} calc=0x{calc_outer:08x}"
        )

    # Verify stock bytes at Patch A sites before modifying.
    for va, old, _new, label in PATCH_A:
        off = va_to_file_offset(va)
        actual = bytes(raw[off : off + len(old)])
        if actual != old:
            raise SystemExit(
                f"Patch A site 0x{va:08x} ({label}) mismatch: actual {actual.hex()} != stock {old.hex()}"
            )

    # Verify worker guard region before patching.
    guard_off = va_to_file_offset(WORKER_END_VA)
    guard_before = bytes(raw[guard_off : guard_off + 16])
    if guard_before[:8] != bytes.fromhex("10 b5 4f f0 ff 30 4f f0"):
        raise SystemExit(f"unexpected bytes at guard 0x{WORKER_END_VA:08x}: {guard_before.hex()}")

    with tempfile.TemporaryDirectory(prefix="flashdump-") as td:
        code = compile_worker(Path(td))
    if verbose:
        print(f"worker .text size: {len(code)} bytes (max {WORKER_MAX_BYTES}), padded to 0x{WORKER_END_VA:08x}")

    # Apply Patch A.
    for va, old, new, label in PATCH_A:
        off = va_to_file_offset(va)
        raw[off : off + len(new)] = new
        if verbose:
            print(f"  Patch A 0x{va:08x}: {old.hex(' ')} -> {new.hex(' ')}  ({label})")

    # Apply Patch B.
    worker_off = va_to_file_offset(WORKER_VA)
    raw[worker_off : worker_off + WORKER_MAX_BYTES] = code
    if verbose:
        print(f"  Patch B 0x{WORKER_VA:08x}..0x{WORKER_END_VA:08x}: replaced {WORKER_MAX_BYTES} bytes")

    # Ensure guard function at 0x1005c31c was not touched.
    if bytes(raw[guard_off : guard_off + 16]) != guard_before:
        raise SystemExit("guard function at 0x1005c31c was modified")

    # Recompute inner CRC, then outer CRC.
    new_inner = zlib.crc32(bytes(raw[INNER_CRC_DATA_OFFSET:])) & 0xFFFFFFFF
    struct.pack_into("<I", raw, INNER_CRC_OFFSET, new_inner)
    new_outer = zlib.crc32(bytes(raw[OUTER_CRC_DATA_OFFSET:])) & 0xFFFFFFFF
    struct.pack_into("<I", raw, OUTER_CRC_OFFSET, new_outer)

    if len(raw) != EXPECTED_SIZE:
        raise SystemExit("internal error: output size changed")
    if struct.unpack_from("<I", raw, INNER_CRC_OFFSET)[0] != new_inner:
        raise SystemExit("internal error: inner CRC write failed")
    if struct.unpack_from("<I", raw, OUTER_CRC_OFFSET)[0] != new_outer:
        raise SystemExit("internal error: outer CRC write failed")

    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_bytes(bytes(raw))
    if verbose:
        print(f"Stock CRCs:   inner=0x{stock_inner:08x} outer=0x{stock_outer:08x}")
        print(f"Patched CRCs: inner=0x{new_inner:08x} outer=0x{new_outer:08x}")
        print(f"Wrote {output_path} ({len(raw)} bytes, delta={len(raw) - EXPECTED_SIZE:+d})")


def main() -> int:
    repo = Path(__file__).resolve().parent.parent
    default_in = repo / "input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"
    default_out = repo / "input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota"
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--input", type=Path, default=default_in, help=f"stock OTA (default: {default_in})")
    ap.add_argument("--output", type=Path, default=default_out, help=f"patched OTA (default: {default_out})")
    ap.add_argument("--quiet", action="store_true")
    args = ap.parse_args()
    build(args.input, args.output, verbose=not args.quiet)
    return 0


if __name__ == "__main__":
    sys.exit(main())
