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
    #   ldr r0, [pc, #0x20]   ; r0 = 0x3800_0000 (PSRAM FB)
    #   ldr r1, [pc, #0x20]   ; r1 = 466 * 466 / 2 = 108578 (word count)
    #   ldr r2, [pc, #0x20]   ; r2 = 0x06d2_06d2 (two teal-green RGB565 pixels)
    # loop:
    #   str r2, [r0]
    #   adds r0, #4
    #   subs r1, #1
    #   bne loop
    #   wfi
    #   b .-2
    code = bytearray()
    code += struct.pack("<H", 0x4808)  # 0x400: ldr r0, [pc, #0x20] -> 0x424 (0x3800_0000)
    code += struct.pack("<H", 0x4909)  # 0x402: ldr r1, [pc, #0x24] -> 0x428 (108578 words)
    code += struct.pack("<H", 0x4A09)  # 0x404: ldr r2, [pc, #0x24] -> 0x42c (0x06d2_06d2)
    # loop @ 0x406:
    code += struct.pack("<H", 0x6002)  # 0x406: str r2, [r0]
    code += struct.pack("<H", 0x3004)  # 0x408: adds r0, #4
    code += struct.pack("<H", 0x3901)  # 0x40a: subs r1, #1
    code += struct.pack("<H", 0xD1FB)  # 0x40c: bne 0x406 (pc=0x410, disp=-10)
    code += struct.pack("<H", 0xBF30)  # 0x40e: wfi
    code += struct.pack("<H", 0xE7FD)  # 0x410: b 0x40e
    # Pad to 0x424 literal pool
    while len(code) < 0x24:
        code += struct.pack("<H", 0xBF00)
    code += struct.pack("<III", 0x3800_0000, (466 * 466) // 2, 0x06D2_06D2)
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
