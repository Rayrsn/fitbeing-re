#!/usr/bin/env python3
"""Generate a minimal real ARMv7-M Thumb-2 demo OS binary targeting ATS3085S (`0x1000_0000`).

Fills the 466x466 RGB565 PSRAM framebuffer (`0x3800_0000`) with a teal-green gradient
and parks cleanly at `wfi` — ready to pack with `krono-emu pack-ota` and boot in `krono-emu`.
"""
import struct
import sys
from pathlib import Path


def build_demo_xip() -> bytes:
    xip = bytearray(b"\xff" * 0x1000)
    # Cortex-M4F vector table at +0x0200 (`VTOR = 0x1000_0200`).
    struct.pack_into(
        "<16I",
        xip,
        0x200,
        0x2FF8_0000,  # Initial SP (top of SRAM)
        0x1000_0401,  # Reset_Handler (Thumb)
        0x1000_0481,  # NMI
        0x1000_0481,  # HardFault
        0, 0, 0, 0, 0, 0, 0,
        0x1000_0481,  # SVCall
        0, 0,
        0x1000_0481,  # PendSV
        0x1000_0481,  # SysTick
    )

    # Reset_Handler @ 0x1000_0400 (Thumb-16):
    # 1) Fill one 466-pixel RGB565 row at SRAM 0x2ff0_4000 with teal-green (0x06d2)
    # 2) Copy all 466 rows to PSRAM FB 0x3800_0000 via real ATS3085S SDMA ch2 (`0x4007_8200`)
    # 3) Park cleanly at `wfi`
    code = bytearray()
    code += struct.pack("<H", 0x480E)  # 0x400: ldr r0, [pc, #0x38] -> 0x43c (0x2ff0_4000)
    code += struct.pack("<H", 0x490F)  # 0x402: ldr r1, [pc, #0x3c] -> 0x440 (233 words)
    code += struct.pack("<H", 0x4A0F)  # 0x404: ldr r2, [pc, #0x3c] -> 0x444 (0x06d2_06d2)
    # fill_row @ 0x406:
    code += struct.pack("<H", 0x6002)  # 0x406: str r2, [r0]
    code += struct.pack("<H", 0x3004)  # 0x408: adds r0, #4
    code += struct.pack("<H", 0x3901)  # 0x40a: subs r1, #1
    code += struct.pack("<H", 0xD1FB)  # 0x40c: bne 0x406
    # SDMA2 setup: r3 = 0x4007_8200, r4 = 0x2ff0_4000, r5 = 0x3800_0000, r6 = 932, r7 = 466
    code += struct.pack("<H", 0x4B0E)  # 0x40e: ldr r3, [pc, #0x38] -> 0x448 (0x4007_8200)
    code += struct.pack("<H", 0x4C0A)  # 0x410: ldr r4, [pc, #0x28] -> 0x43c (0x2ff0_4000)
    code += struct.pack("<H", 0x4D0E)  # 0x412: ldr r5, [pc, #0x38] -> 0x44c (0x3800_0000)
    code += struct.pack("<H", 0x4E0E)  # 0x414: ldr r6, [pc, #0x38] -> 0x450 (932)
    code += struct.pack("<H", 0x4F0E)  # 0x416: ldr r7, [pc, #0x38] -> 0x454 (466)
    code += struct.pack("<H", 0x2000)  # 0x418: movs r0, #0
    code += struct.pack("<H", 0x6018)  # 0x41a: str r0, [r3, #0x00] (CTL = 0 linear)
    code += struct.pack("<H", 0x609C)  # 0x41c: str r4, [r3, #0x08] (SADDR)
    code += struct.pack("<H", 0x619E)  # 0x41e: str r6, [r3, #0x18] (BC = 932)
    code += struct.pack("<H", 0x2101)  # 0x420: movs r1, #1
    # row_loop @ 0x422:
    code += struct.pack("<H", 0x611D)  # 0x422: str r5, [r3, #0x10] (DADDR)
    code += struct.pack("<H", 0x6059)  # 0x424: str r1, [r3, #0x04] (START = 1)
    code += struct.pack("<H", 0x19AD)  # 0x426: adds r5, r5, r6 (dst += 932)
    code += struct.pack("<H", 0x3F01)  # 0x428: subs r7, #1
    code += struct.pack("<H", 0xD1FA)  # 0x42a: bne 0x422 (pc=0x42e, disp=-12)
    code += struct.pack("<H", 0xBF30)  # 0x42c: wfi
    code += struct.pack("<H", 0xE7FD)  # 0x42e: b 0x42c
    while len(code) < 0x3C:
        code += struct.pack("<H", 0xBF00)
    code += struct.pack(
        "<IIIIIII",
        0x2FF0_4000,  # 0x43c: SRAM row buffer
        233,          # 0x440: 466 px / 2
        0x06D2_06D2,  # 0x444: teal-green RGB565
        0x4007_8200,  # 0x448: SDMA ch2 base
        0x3800_0000,  # 0x44c: PSRAM FB
        466 * 2,      # 0x450: row bytes
        466,          # 0x454: row count
    )
    xip[0x400 : 0x400 + len(code)] = code

    # Default_Handler @ 0x1000_0480: wfi; b .-2
    xip[0x480:0x484] = struct.pack("<HH", 0xBF30, 0xE7FD)
    return bytes(xip)


def main() -> None:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("/tmp/opencode/demo_os.bin")
    out.parent.mkdir(parents=True, exist_ok=True)
    data = build_demo_xip()
    out.write_bytes(data)
    print(f"Wrote demo ATS3085S OS XIP binary ({len(data)} bytes) -> {out}")


if __name__ == "__main__":
    main()
