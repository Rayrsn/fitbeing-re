#!/usr/bin/env python3
"""BlueZ BLE OTA flasher for Zeblaze Btalk 3 GPS (ATS3085S / HW ID 4058).

Implements the exact 0xD1 / 0xD2 / 0xD4 window-ACK protocol verified in
`mobile/src/ble/creekBle.ts` (`uploadFirmwareOta`) and
`mobile/src/protocol/creekProto.ts`:

  * 0xD1 start:  [0xD1, seq=0] + u32_le(total) + u32_le(total) + u8(prn=8) + utf8(name) + 0x00
  * 0xD2 middle: [0xD2, seq=1..255 wrapping] + payload (chunk = mtu - 2 = 242 B)
                 watch sends 0xD2 ACK after each full window of `prn` chunks
  * 0xD4 end:    [0xD4, seq=0, status=0] + u32_le(crc16_ccitt_false(ota_bytes))

Refuses to transmit without `--apply`. Always validates outer magic (0xDEEBEEFA),
inner magic (0xA578875A), dev_id (4058), and both IEEE CRC-32 checksums before
touching BLE. Also verifies live device_id == 4058 and battery >= 30%.
"""

from __future__ import annotations

import argparse
import json
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from creek_ble import find_char_path  # noqa: E402
from creek_proto import (  # noqa: E402
    CMD_DEVICE_INFO,
    CMD_MTU,
    CREEK_RX_CHAR_UUID,
    CREEK_TX_CHAR_UUID,
    FILE_OP_END,
    FILE_OP_MIDDLE,
    FILE_OP_START,
    FrameReassembler,
    build_frame,
    crc16_ccitt_false,
    decode_device_info,
    pb_decode,
)

DEFAULT_MAC = "F4:4E:FD:A2:F2:6F"
EXPECTED_DEV_ID = 4058
MIN_BATTERY = 30
PRN_WINDOW = 8


def validate_ota_image(data: bytes) -> dict:
    if len(data) < 0x100:
        raise ValueError(f"OTA too small: {len(data)} bytes")
    outer_magic, outer_crc_f, _total, _cnt, dev_id = struct.unpack_from("<IIIII", data, 0)
    inner_magic = struct.unpack_from("<I", data, 0x2C)[0]
    inner_crc_f = struct.unpack_from("<I", data, 0x38)[0]
    calc_outer = zlib.crc32(data[0x2C:]) & 0xFFFFFFFF
    calc_inner = zlib.crc32(data[0x6C:]) & 0xFFFFFFFF
    if outer_magic != 0xDEEBEEFA:
        raise ValueError(f"outer magic mismatch: 0x{outer_magic:08x}")
    if inner_magic != 0xA578875A:
        raise ValueError(f"inner magic mismatch: 0x{inner_magic:08x}")
    if dev_id != EXPECTED_DEV_ID:
        raise ValueError(f"dev_id mismatch: {dev_id} != {EXPECTED_DEV_ID}")
    if outer_crc_f != calc_outer:
        raise ValueError(f"outer CRC mismatch: field=0x{outer_crc_f:08x} calc=0x{calc_outer:08x}")
    if inner_crc_f != calc_inner:
        raise ValueError(f"inner CRC mismatch: field=0x{inner_crc_f:08x} calc=0x{calc_inner:08x}")
    return {
        "size": len(data),
        "dev_id": dev_id,
        "outer_crc": f"0x{outer_crc_f:08x}",
        "inner_crc": f"0x{inner_crc_f:08x}",
        "crc16_ccitt_false": f"0x{crc16_ccitt_false(data):04x}",
    }


def build_ota_start_packet(remote_name: str, total_size: int, *, prn: int = PRN_WINDOW, seq: int = 0) -> bytes:
    """Matches mobile/src/protocol/creekProto.ts buildFileStartPacket exactly."""
    return (
        bytes([FILE_OP_START, seq & 0xFF])
        + struct.pack("<II", total_size, total_size)
        + bytes([prn & 0xFF])
        + remote_name.encode("utf-8")
        + b"\x00"
    )


def build_ota_middle_packets(data: bytes, *, mtu: int = 244) -> list[bytes]:
    chunk_size = max(16, mtu - 2)
    out: list[bytes] = []
    pos = 0
    seq = 1
    while pos < len(data):
        chunk = data[pos : pos + chunk_size]
        pos += len(chunk)
        out.append(bytes([FILE_OP_MIDDLE, seq & 0xFF]) + chunk)
        seq = (seq + 1) & 0xFF
    return out


def build_ota_end_packet(data: bytes, *, status: int = 0, seq: int = 0) -> bytes:
    crc = crc16_ccitt_false(data)
    return bytes([FILE_OP_END, seq & 0xFF, status & 0xFF]) + struct.pack("<I", crc)


def flash_bluez(
    mac: str,
    ota_bytes: bytes,
    remote_name: str,
    *,
    prn: int = PRN_WINDOW,
    mtu: int = 244,
    min_battery: int = MIN_BATTERY,
    inter_chunk_delay: float = 0.012,
) -> None:
    import dbus
    import dbus.mainloop.glib
    from gi.repository import GLib

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    bus = dbus.SystemBus()
    dev_path = f"/org/bluez/hci0/dev_{mac.upper().replace(':', '_')}"
    dev = dbus.Interface(bus.get_object("org.bluez", dev_path), "org.bluez.Device1")

    connected_here = False
    try:
        props = dbus.Interface(bus.get_object("org.bluez", dev_path), "org.freedesktop.DBus.Properties")
        is_conn = bool(props.Get("org.bluez.Device1", "Connected"))
    except Exception:
        is_conn = False

    if not is_conn:
        print(f"Scanning & connecting LE to {mac}...", flush=True)
        res = subprocess.run(["bluetoothctl", "le.connect", mac], capture_output=True, text=True)
        if res.returncode != 0:
            subprocess.run(["bluetoothctl", "--timeout", "6", "scan", "on"], capture_output=True, text=True)
            subprocess.run(["bluetoothctl", "le.connect", mac], check=True)
        connected_here = True
        deadline = time.time() + 15.0
        while time.time() < deadline:
            if find_char_path(bus, mac, CREEK_TX_CHAR_UUID) and find_char_path(bus, mac, CREEK_RX_CHAR_UUID):
                break
            time.sleep(0.3)
        time.sleep(0.5)

    tx_path = find_char_path(bus, mac, CREEK_TX_CHAR_UUID)
    rx_path = find_char_path(bus, mac, CREEK_RX_CHAR_UUID)
    if not tx_path or not rx_path:
        raise RuntimeError(f"Creek GATT characteristics not found on {mac}")

    tx_char = dbus.Interface(bus.get_object("org.bluez", tx_path), "org.bluez.GattCharacteristic1")
    rx_char = dbus.Interface(bus.get_object("org.bluez", rx_path), "org.bluez.GattCharacteristic1")

    reassembler = FrameReassembler()
    ctx = GLib.MainContext.default()
    ack_queue: dict[int, list[bytes]] = {}
    frame_queue: list = []

    def on_props_changed(iface, changed, _invalidated, path=None):
        if path != rx_path or iface != "org.bluez.GattCharacteristic1":
            return
        val = changed.get("Value")
        if val is None:
            return
        raw = bytes(int(b) for b in val)
        if len(raw) >= 2 and 0xD1 <= raw[0] <= 0xDC:
            ack_queue.setdefault(raw[0], []).append(raw)
            return
        frame = reassembler.feed(raw)
        if frame is not None:
            frame_queue.append(frame)

    def write_pkt(pkt: bytes) -> None:
        tx_char.WriteValue(
            dbus.Array([dbus.Byte(b) for b in pkt], signature="y"),
            {"type": dbus.String("command")},
        )

    def pump_until(predicate, timeout: float):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            res = predicate()
            if res is not None:
                return res
            while ctx.pending():
                ctx.iteration(False)
            time.sleep(0.002)
        return predicate()

    def wait_ack(op: int, timeout: float) -> bytes | None:
        def pop():
            q = ack_queue.get(op)
            return q.pop(0) if q else None

        return pump_until(pop, timeout)

    def send_cmd(cmd_id: int, payload: bytes, seq: int = 1, timeout: float = 8.0):
        frame_queue.clear()
        for pkt in build_frame(cmd_id, payload, seq=seq):
            write_pkt(pkt)
            time.sleep(0.05)

        def pop():
            for i, f in enumerate(frame_queue):
                if f.cmd_id == cmd_id or f.cmd_id == (cmd_id & 0xFF):
                    return frame_queue.pop(i)
            return None

        return pump_until(pop, timeout)

    sig = bus.add_signal_receiver(
        on_props_changed,
        dbus_interface="org.freedesktop.DBus.Properties",
        signal_name="PropertiesChanged",
        path=rx_path,
        path_keyword="path",
    )

    try:
        rx_char.StartNotify()
        time.sleep(0.2)

        # Pre-flight live checks
        di_frame = send_cmd(CMD_DEVICE_INFO, b"", seq=1)
        if di_frame is None:
            raise RuntimeError("No CMD 0x0001 device-info reply from watch")
        di = decode_device_info(di_frame.payload)
        dev_id = di.get("device_id")
        raw_fields = di.get("raw_fields") or {}
        batt_field = raw_fields.get("11")
        battery = batt_field.get("3") if isinstance(batt_field, dict) else None
        print(f"Watch check: device_id={dev_id} battery={battery}%", flush=True)
        if dev_id != EXPECTED_DEV_ID:
            raise RuntimeError(f"Watch device_id mismatch: {dev_id} != {EXPECTED_DEV_ID}")
        if isinstance(battery, int) and battery < min_battery:
            raise RuntimeError(f"Watch battery too low: {battery}% < {min_battery}%")

        mtu_frame = send_cmd(CMD_MTU, b"\x08\x01", seq=2)
        if mtu_frame is not None:
            p = pb_decode(mtu_frame.payload) or {}
            live_mtu = p.get(2, [None])[0]
            print(f"Watch check: negotiated MTU={live_mtu}", flush=True)
            if isinstance(live_mtu, int) and live_mtu >= 23:
                mtu = min(mtu, live_mtu)

        start_pkt = build_ota_start_packet(remote_name, len(ota_bytes), prn=prn, seq=0)
        mid_pkts = build_ota_middle_packets(ota_bytes, mtu=mtu)
        end_pkt = build_ota_end_packet(ota_bytes, status=0, seq=0)
        total_chunks = len(mid_pkts)
        print(
            f"OTA plan: name={remote_name} size={len(ota_bytes)} mtu={mtu} prn={prn} chunks={total_chunks}",
            flush=True,
        )

        # 1. Start (0xD1)
        ack_queue.clear()
        write_pkt(start_pkt)
        start_ack = wait_ack(FILE_OP_START, 10.0)
        if start_ack is None:
            raise RuntimeError("OTA aborted: 0xD1 start ACK timeout")
        print(f"0xD1 ACK: {start_ack.hex()}", flush=True)
        if len(start_ack) >= 3 and start_ack[2] != 0:
            raise RuntimeError(f"OTA aborted: watch rejected 0xD1 start (status={start_ack[2]})")

        # 2. Middle chunks (0xD2) in windows of `prn`
        t0 = time.monotonic()
        for i, pkt in enumerate(mid_pkts):
            is_win_end = (i + 1) % prn == 0
            is_last = i == total_chunks - 1
            write_pkt(pkt)
            if is_win_end:
                mid_ack = wait_ack(FILE_OP_MIDDLE, 8.0)
                if mid_ack is None:
                    raise RuntimeError(f"OTA aborted at chunk {i + 1}/{total_chunks}: 0xD2 window ACK timeout")
                if len(mid_ack) >= 3 and mid_ack[2] != 0:
                    raise RuntimeError(
                        f"OTA aborted at chunk {i + 1}/{total_chunks}: watch error (status={mid_ack[2]})"
                    )
            else:
                time.sleep(0.030 if is_last else inter_chunk_delay)

            if (i + 1) % 256 == 0 or is_last or i == 0:
                elapsed = max(time.monotonic() - t0, 1e-6)
                sent_bytes = min(len(ota_bytes), (i + 1) * (mtu - 2))
                rate = (sent_bytes / 1024.0) / elapsed
                pct = ((i + 1) / total_chunks) * 100.0
                print(
                    f"  TX {i + 1:5d}/{total_chunks} ({pct:5.1f}%)  {sent_bytes:7d} B  {rate:5.2f} KiB/s",
                    flush=True,
                )

        # 3. End (0xD4)
        print("Sending 0xD4 end packet (waiting up to 30s for watch CRC check & ACK)...", flush=True)
        write_pkt(end_pkt)
        end_ack = wait_ack(FILE_OP_END, 30.0)
        if end_ack is None:
            raise RuntimeError("OTA end: no 0xD4 ACK within 30s")
        print(f"0xD4 ACK: {end_ack.hex()}", flush=True)
        if len(end_ack) >= 3 and end_ack[2] not in (0, 11):
            raise RuntimeError(f"Watch rejected OTA firmware (status={end_ack[2]})")
        print("OTA COMPLETE — watch should verify & reboot now.", flush=True)
    finally:
        sig.remove()
        try:
            rx_char.StopNotify()
        except Exception:
            pass
        if connected_here:
            try:
                dev.Disconnect()
            except Exception:
                pass


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("ota_path", type=Path, help="Path to validated .ota image")
    ap.add_argument("--mac", default=DEFAULT_MAC)
    ap.add_argument(
        "--remote-name",
        default="cps02_bymm01_v1.0.6_2025102410.ota",
        help="Remote filename sent in 0xD1 start packet (must end in .ota)",
    )
    ap.add_argument("--prn", type=int, default=PRN_WINDOW)
    ap.add_argument("--mtu", type=int, default=244)
    ap.add_argument("--delay", type=float, default=0.012, help="Inter-chunk delay inside window (seconds)")
    ap.add_argument("--dry-run", action="store_true", help="Validate OTA and print framing summary only")
    ap.add_argument("--apply", action="store_true", help="Actually flash the watch over BLE")
    args = ap.parse_args()

    ota_bytes = args.ota_path.read_bytes()
    meta = validate_ota_image(ota_bytes)
    start_pkt = build_ota_start_packet(args.remote_name, len(ota_bytes), prn=args.prn)
    mid_pkts = build_ota_middle_packets(ota_bytes, mtu=args.mtu)
    end_pkt = build_ota_end_packet(ota_bytes)
    summary = {
        "file": str(args.ota_path),
        "remote_name": args.remote_name,
        **meta,
        "prn": args.prn,
        "mtu": args.mtu,
        "chunks": len(mid_pkts),
        "start_hex": start_pkt.hex(),
        "end_hex": end_pkt.hex(),
    }
    print(json.dumps(summary, indent=2), flush=True)
    if args.dry_run or not args.apply:
        print("Dry-run only. Re-run with --apply to transmit over BLE.")
        return 0
    flash_bluez(
        args.mac,
        ota_bytes,
        args.remote_name,
        prn=args.prn,
        mtu=args.mtu,
        inter_chunk_delay=args.delay,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
