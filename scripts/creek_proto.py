#!/usr/bin/env python3
"""Pure-Python Creek Wearable BLE framing, CRC-16, and minimal protobuf codec.

Verified byte-for-byte against live Btalk 3 GPS (leopard, 4058) btsnoop captures:
- Service: 00000ff0-0000-1000-8000-00805f9b34fb
- TX (Phone -> Watch): 00000001-0000-1000-8000-00805f9b34fb (write-without-response)
- RX (Watch -> Phone): 00000002-0000-1000-8000-00805f9b34fb (notify)
"""

from __future__ import annotations

import datetime
import struct
from dataclasses import dataclass
from typing import Any

CREEK_SERVICE_UUID = "00000ff0-0000-1000-8000-00805f9b34fb"
CREEK_TX_CHAR_UUID = "00000001-0000-1000-8000-00805f9b34fb"
CREEK_RX_CHAR_UUID = "00000002-0000-1000-8000-00805f9b34fb"

CMD_DEVICE_INFO = 0x0001
CMD_TIME = 0x0002
CMD_USER_INFO = 0x0003
CMD_LANGUAGE = 0x0004
CMD_BINDING = 0x0005
CMD_SYSTEM = 0x0006
CMD_ALARM = 0x0007
CMD_DISTURB = 0x0008
CMD_SCREEN = 0x0009
CMD_HEALTH = 0x000E
CMD_SPORT_TYPE = 0x0015
CMD_WATCH_DIAL = 0x0016
CMD_FIND_PHONE = 0x0018
CMD_TABLE = 0x001E
CMD_MTU = 0x0022


def crc16_ccitt_false(data: bytes) -> int:
    crc = 0xFFFF
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) & 0xFFFF if (crc & 0x8000) else (crc << 1) & 0xFFFF
    return crc


# ── Minimal Protobuf Encoder / Decoder ────────────────────────────────────────


def pb_encode_varint(value: int) -> bytes:
    if value < 0:
        value &= (1 << 64) - 1
    out = bytearray()
    while True:
        b = value & 0x7F
        value >>= 7
        if value:
            out.append(b | 0x80)
        else:
            out.append(b)
            break
    return bytes(out)


def pb_field_varint(field_num: int, value: int) -> bytes:
    return pb_encode_varint((field_num << 3) | 0) + pb_encode_varint(value)


def pb_field_bytes(field_num: int, data: bytes) -> bytes:
    return pb_encode_varint((field_num << 3) | 2) + pb_encode_varint(len(data)) + data


def pb_read_varint(buf: bytes, pos: int) -> tuple[int, int]:
    val = 0
    shift = 0
    while pos < len(buf):
        b = buf[pos]
        pos += 1
        val |= (b & 0x7F) << shift
        if not (b & 0x80):
            return val, pos
        shift += 7
    raise ValueError("Truncated varint")


def pb_decode(buf: bytes, depth: int = 0) -> dict[int, list[Any]] | None:
    """Decode raw protobuf wire bytes into {field_num: [values...]}."""
    pos = 0
    out: dict[int, list[Any]] = {}
    while pos < len(buf):
        try:
            tag, pos = pb_read_varint(buf, pos)
            fn, wt = tag >> 3, tag & 7
            if fn == 0:
                return None
            if wt == 0:
                val, pos = pb_read_varint(buf, pos)
                out.setdefault(fn, []).append(val)
            elif wt == 2:
                ln, pos = pb_read_varint(buf, pos)
                if pos + ln > len(buf):
                    return None
                sub = buf[pos : pos + ln]
                pos += ln
                out.setdefault(fn, []).append(sub)
            elif wt == 5:
                if pos + 4 > len(buf):
                    return None
                val = struct.unpack_from("<I", buf, pos)[0]
                pos += 4
                out.setdefault(fn, []).append(val)
            elif wt == 1:
                if pos + 8 > len(buf):
                    return None
                val = struct.unpack_from("<Q", buf, pos)[0]
                pos += 8
                out.setdefault(fn, []).append(val)
            else:
                return None
        except Exception:
            return None
    return out


def pb_pretty(buf: bytes, depth: int = 0) -> Any:
    """Recursively convert raw protobuf bytes into JSON-friendly structure."""
    parsed = pb_decode(buf, depth)
    if parsed is None:
        return {"_raw_hex": buf.hex()}
    res: dict[str, Any] = {}
    for fn, vals in sorted(parsed.items()):
        rendered = []
        for v in vals:
            if isinstance(v, bytes):
                if not v:
                    rendered.append("")
                elif all(32 <= c < 127 for c in v) and len(v) >= 2:
                    rendered.append(v.decode("ascii"))
                elif depth < 3 and len(v) >= 2:
                    sub = pb_decode(v, depth + 1)
                    if sub is not None and len(sub) > 0:
                        rendered.append(pb_pretty(v, depth + 1))
                    else:
                        rendered.append(v.hex())
                else:
                    rendered.append(v.hex())
            else:
                rendered.append(v)
        res[str(fn)] = rendered[0] if len(rendered) == 1 else rendered
    return res


# ── Creek Frame Builder & Reassembler ─────────────────────────────────────────


@dataclass(frozen=True)
class CreekFrame:
    seq: int
    direction: int
    version: int
    cmd_id: int
    total_len: int
    reserved: bytes
    payload: bytes
    crc_valid: bool | None


def build_frame(
    cmd_id: int,
    payload: bytes = b"",
    *,
    seq: int = 1,
    dir_type: int = 1,
    version: int = 1,
    rsv: bytes = b"\x00\x00\x00",
    mtu: int = 244,
    include_empty_crc: bool = True,
) -> list[bytes]:
    """Encode a Creek command into one or more BLE write packets (0xC1 / 0xC2 / 0xC3)."""
    total_len = 11 + len(payload)
    header = struct.pack(
        ">BBBBHH",
        0xC1,
        seq & 0xFF,
        dir_type & 0xFF,
        version & 0xFF,
        cmd_id & 0xFFFF,
        0,  # placeholder for LE length
    )
    header = header[:6] + struct.pack("<H", total_len) + rsv[:3].ljust(3, b"\x00")
    raw = header + payload
    if not payload and include_empty_crc:
        raw += b"\x00\x00"

    if len(raw) <= mtu:
        return [raw]

    packets = [raw[:mtu]]
    offset = mtu
    chunk_size = mtu - 2
    while offset < len(raw):
        chunk = raw[offset : offset + chunk_size]
        offset += len(chunk)
        ctrl = 0xC3 if offset >= len(raw) else 0xC2
        packets.append(bytes([ctrl, seq & 0xFF]) + chunk)
    return packets


class FrameReassembler:
    """Reassembles fragmented RX notifications (0xC1 / 0xC2 / 0xC3) into CreekFrames."""

    def __init__(self) -> None:
        self._inflight: dict[int, tuple[int, bytearray]] = {}

    def feed(self, packet: bytes) -> CreekFrame | None:
        if len(packet) < 2:
            return None
        ctrl, seq = packet[0], packet[1]
        if ctrl == 0xC1 and len(packet) >= 11:
            tlen = struct.unpack_from("<H", packet, 6)[0]
            if len(packet) >= tlen:
                return self._finalize(packet)
            self._inflight[seq] = (tlen, bytearray(packet))
            return None
        if ctrl == 0xC2 and seq in self._inflight:
            self._inflight[seq][1].extend(packet[2:])
            return None
        if ctrl == 0xC3 and seq in self._inflight:
            _, buf = self._inflight.pop(seq)
            buf.extend(packet[2:])
            return self._finalize(bytes(buf))
        return None

    def _finalize(self, raw: bytes) -> CreekFrame:
        tlen = struct.unpack_from("<H", raw, 6)[0]
        cmd_id = struct.unpack_from(">H", raw, 4)[0]
        has_crc = len(raw) == tlen + 2
        crc_valid: bool | None = None
        if has_crc:
            expected = struct.unpack("<H", raw[-2:])[0]
            crc_valid = expected == crc16_ccitt_false(raw[:-2])
            payload = raw[11:-2]
        else:
            payload = raw[11:tlen]
        return CreekFrame(
            seq=raw[1],
            direction=raw[2],
            version=raw[3],
            cmd_id=cmd_id,
            total_len=tlen,
            reserved=raw[8:11],
            payload=payload,
            crc_valid=crc_valid,
        )


# ── High-Level Safe Command Builders ──────────────────────────────────────────


def build_time_sync_payload(now: datetime.datetime | None = None) -> bytes:
    now = now or datetime.datetime.now().astimezone()
    offset_min = int((now.utcoffset() or datetime.timedelta()).total_seconds() // 60)
    time_msg = (
        pb_field_varint(1, now.year)
        + pb_field_varint(2, now.month)
        + pb_field_varint(3, now.day)
        + pb_field_varint(4, now.hour)
        + pb_field_varint(5, now.minute)
        + pb_field_varint(6, now.second)
        + pb_field_varint(7, now.weekday())
        + pb_field_varint(8, int(now.timestamp()))
        + pb_field_varint(9, offset_min)
    )
    return pb_field_varint(1, 2) + pb_field_bytes(2, time_msg)


def decode_device_info(payload: bytes) -> dict[str, Any]:
    parsed = pb_decode(payload) or {}
    res: dict[str, Any] = {}
    if 1 in parsed:
        res["device_id"] = parsed[1][0]
    if 9 in parsed and isinstance(parsed[9][0], bytes):
        res["ble_mac_le"] = parsed[9][0].hex(":")
    if 18 in parsed and isinstance(parsed[18][0], bytes):
        res["gnss_module"] = parsed[18][0].decode("ascii", errors="replace")
    if 19 in parsed and isinstance(parsed[19][0], bytes):
        scr = pb_decode(parsed[19][0]) or {}
        if 1 in scr and 2 in scr:
            res["screen"] = f"{scr[1][0]}x{scr[2][0]}"
            if 3 in scr:
                res["screen_radius"] = scr[3][0]
    res["raw_fields"] = pb_pretty(payload)
    return res


def decode_watch_dials(payload: bytes) -> dict[str, Any]:
    parsed = pb_decode(payload) or {}
    dials = []
    for item in parsed.get(10, []):
        if isinstance(item, bytes):
            d = pb_decode(item) or {}
            dials.append(
                {
                    "type": d.get(1, [None])[0],
                    "slot": d.get(2, [None])[0],
                    "size_bytes": d.get(3, [None])[0],
                    "name": d[4][0].decode("ascii", errors="replace") if 4 in d else "",
                }
            )
    return {
        "installed_count": parsed.get(5, [len(dials)])[0],
        "max_slots": parsed.get(4, [None])[0],
        "total_bytes": parsed.get(11, [None])[0],
        "free_bytes": parsed.get(12, [None])[0],
        "active": parsed[14][0].decode("ascii", errors="replace") if 14 in parsed else "",
        "dials": dials,
    }
