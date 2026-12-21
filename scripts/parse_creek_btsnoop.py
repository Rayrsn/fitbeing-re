#!/usr/bin/env python3
"""Reassemble and summarize Creek Wearable BLE frames from a btsnoop capture."""

import shutil
import struct
import sys
import subprocess
from collections import defaultdict


def crc16_ccitt(data: bytes) -> int:
    crc = 0xFFFF
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) & 0xFFFF if (crc & 0x8000) else (crc << 1) & 0xFFFF
    return crc


def main() -> None:
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <btsnoop_hci.cfa|log> [tx_handle=0x0026] [rx_handle=0x0028]")
        sys.exit(1)

    path = sys.argv[1]
    tx_h = sys.argv[2] if len(sys.argv) > 2 else "0x0026"
    rx_h = sys.argv[3] if len(sys.argv) > 3 else "0x0028"

    if not shutil.which("tshark"):
        print("Error: tshark not found in PATH. Install Wireshark CLI (tshark) to parse btsnoop captures.", file=sys.stderr)
        sys.exit(1)

    r = subprocess.run(
        [
            "tshark", "-r", path,
            "-Y", f"(btatt.handle == {tx_h} || btatt.handle == {rx_h}) && btatt.value",
            "-T", "fields", "-e", "frame.number", "-e", "btatt.handle", "-e", "btatt.value",
        ],
        capture_output=True, text=True, check=True,
    )

    frames = []
    inflight = {}
    for line in r.stdout.splitlines():
        parts = line.split("\t")
        if len(parts) < 3 or not parts[2]:
            continue
        fno, hdl, val = int(parts[0]), parts[1], bytes.fromhex(parts[2])
        if len(val) < 2 or val[0] not in (0xC1, 0xC2, 0xC3):
            continue
        direction = "TX" if hdl == tx_h else "RX"
        ctrl, seq = val[0], val[1]
        key = (direction, seq)
        if ctrl == 0xC1 and len(val) >= 11:
            tlen = struct.unpack_from("<H", val, 6)[0]
            if len(val) >= tlen:
                frames.append((fno, direction, val))
            else:
                inflight[key] = [fno, direction, bytearray(val), tlen]
        elif ctrl == 0xC2 and key in inflight:
            inflight[key][2].extend(val[2:])
        elif ctrl == 0xC3 and key in inflight:
            inflight[key][2].extend(val[2:])
            fno0, d0, buf, _ = inflight.pop(key)
            frames.append((fno0, d0, bytes(buf)))

    by_cmd = defaultdict(lambda: {"TX": 0, "RX": 0, "rsv": set()})
    rx_crc_ok = rx_crc_tot = 0
    for _, d, b in frames:
        cid = struct.unpack_from(">H", b, 4)[0]
        tlen = struct.unpack_from("<H", b, 6)[0]
        by_cmd[cid][d] += 1
        by_cmd[cid]["rsv"].add(b[10])
        if d == "RX" and len(b) == tlen + 2:
            rx_crc_tot += 1
            if struct.unpack("<H", b[-2:])[0] == crc16_ccitt(b[:-2]):
                rx_crc_ok += 1

    print(f"Frames: {len(frames)} (inflight={len(inflight)}), RX CRC-16/CCITT-FALSE valid: {rx_crc_ok}/{rx_crc_tot}")
    print(f"\n{'cmd_id':>8} {'dec':>5} {'TX':>4} {'RX':>4}  rsv[2]")
    for cid in sorted(by_cmd):
        info = by_cmd[cid]
        print(f"0x{cid:04x} {cid:5d} {info['TX']:4d} {info['RX']:4d}  {sorted(info['rsv'])}")


if __name__ == "__main__":
    main()
