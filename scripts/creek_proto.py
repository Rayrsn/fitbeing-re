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
CMD_HEALTH_SYNC = 0x010E
CMD_UPDATE = 0x0010
CMD_WEATHER = 0x0012
CMD_MESSAGE = 0x0113
CMD_SPORT_TYPE = 0x0015
CMD_WATCH_DIAL = 0x0016
CMD_FIND_PHONE = 0x0018
CMD_EVENT = 0x001D
CMD_TABLE = 0x001E
CMD_LOG = 0x0020
CMD_SENSOR = 0x0021
CMD_MTU = 0x0022
CMD_APP_LIST = 0x0026
CMD_FILE_TRAN = 0x0042
CMD_HEALTH_REALTIME = 0x0044

OPERATE_INVALID = 0
OPERATE_INQUIRE = 1
OPERATE_SET = 2

DIAL_OP_INQUIRE = 0
DIAL_OP_SET = 1
DIAL_OP_DELETE = 2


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


def pb_field_string(field_num: int, text: str) -> bytes:
    return pb_field_bytes(field_num, text.encode("utf-8"))


def pb_field_bool(field_num: int, value: bool) -> bytes:
    return pb_field_varint(field_num, 1 if value else 0)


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


def build_find_watch_payload(*, start: bool = True) -> bytes:
    """protocol_find_phone_watch_operate (0x0018)."""
    return pb_field_varint(1, OPERATE_SET) + pb_field_bool(3, start)


def build_screen_set_payload(
    *,
    level: int | None = None,
    show_interval: int | None = None,
    raise_wrist: bool | None = None,
    aod_switch: bool | None = None,
    night_auto: bool | None = None,
    night_start: tuple[int, int] = (22, 0),
    night_end: tuple[int, int] = (7, 0),
    night_level: int = 20,
) -> bytes:
    """protocol_screen_brightness_operate (0x0009)."""
    out = bytearray(pb_field_varint(1, OPERATE_SET))
    if level is not None:
        out += pb_field_varint(2, max(0, min(100, int(level))))
        out += pb_field_bool(8, True)  # levelFlag
    if show_interval is not None:
        out += pb_field_varint(3, int(show_interval))
    if night_auto is not None:
        night_msg = (
            pb_field_bool(1, night_auto)
            + pb_field_varint(2, night_start[0])
            + pb_field_varint(3, night_start[1])
            + pb_field_varint(4, night_end[0])
            + pb_field_varint(5, night_end[1])
            + pb_field_varint(6, max(0, min(100, int(night_level))))
        )
        out += pb_field_bytes(4, night_msg)
    if aod_switch is not None:
        out += pb_field_bool(5, aod_switch)
    if raise_wrist is not None:
        out += pb_field_bool(6, raise_wrist)
    return bytes(out)


def build_dial_set_payload(dial_name: str) -> bytes:
    """protocol_watch_dial_plate_operate (0x0016) — switch active dial."""
    return pb_field_varint(1, DIAL_OP_SET) + pb_field_string(2, dial_name)


def build_dial_delete_payload(dial_name: str) -> bytes:
    """protocol_watch_dial_plate_operate (0x0016) — delete installed dial."""
    return pb_field_varint(1, DIAL_OP_DELETE) + pb_field_string(2, dial_name)


def build_alarm_set_payload(
    *,
    alarm_id: int = 1,
    hour: int = 7,
    minute: int = 0,
    enabled: bool = True,
    repeat: list[bool] | None = None,
    vibrate: bool = True,
    later_remind: bool = False,
    later_repeat: int = 3,
    later_min: int = 10,
    name: str = "",
    alarm_type: int = 0,
) -> bytes:
    """protocol_alarm_operate (0x0007) — create/update a single alarm item."""
    days = repeat if repeat and len(repeat) == 7 else [False] * 7
    item = bytearray()
    item += pb_field_varint(1, int(alarm_id))
    item += pb_field_varint(2, 1)  # dispStatus = DISP_ON
    item += pb_field_varint(3, int(alarm_type))
    item += pb_field_varint(4, max(0, min(23, int(hour))))
    item += pb_field_varint(5, max(0, min(59, int(minute))))
    item += pb_field_bool(6, enabled)
    for d in days:
        item += pb_field_bool(7, bool(d))
    item += pb_field_bool(8, later_remind)
    item += pb_field_varint(9, int(later_repeat))
    item += pb_field_varint(10, int(later_min))
    item += pb_field_bool(11, vibrate)
    if name:
        item += pb_field_string(12, name)
    return pb_field_varint(1, OPERATE_SET) + pb_field_varint(2, 1) + pb_field_bytes(3, bytes(item))


def build_disturb_set_payload(
    *,
    enabled: bool = True,
    start_hour: int = 23,
    start_minute: int = 0,
    end_hour: int = 7,
    end_minute: int = 0,
    repeat: list[bool] | None = None,
    disturb_id: int = 1,
    all_day: bool = False,
) -> bytes:
    """protocol_disturb_operate (0x0008)."""
    out = bytearray()
    out += pb_field_varint(1, OPERATE_SET)
    out += pb_field_bool(3, enabled)
    out += pb_field_varint(5, 1 if enabled else 2)  # switch_type: 1=ON, 2=OFF
    if not all_day:
        days = repeat if repeat and len(repeat) == 7 else [True] * 7
        item = bytearray()
        item += pb_field_varint(1, int(disturb_id))
        item += pb_field_varint(2, max(0, min(23, int(start_hour))))
        item += pb_field_varint(3, max(0, min(59, int(start_minute))))
        item += pb_field_varint(4, max(0, min(23, int(end_hour))))
        item += pb_field_varint(5, max(0, min(59, int(end_minute))))
        for d in days:
            item += pb_field_bool(6, bool(d))
        item += pb_field_bool(7, enabled)
        out += pb_field_varint(2, 1)
        out += pb_field_bytes(4, bytes(item))
    return bytes(out)


def build_weather_push_payload(
    *,
    cur_temp: int,
    max_temp: int,
    min_temp: int,
    weather_type: int = 32,
    city: str = "Local",
    humidity: int = 50,
    rain_prob: int = 0,
    wind_speed: int = 0,
    wind_level: int = 0,
    uv: int = 0,
    aqi: int = 0,
    now: datetime.datetime | None = None,
) -> bytes:
    """protocol_weather_operate (0x0012)."""
    now = now or datetime.datetime.now()
    detail = bytearray()
    detail += pb_field_varint(1, now.month)
    detail += pb_field_varint(2, now.day)
    detail += pb_field_varint(3, now.hour)
    detail += pb_field_varint(4, now.minute)
    detail += pb_field_varint(5, now.weekday())
    detail += pb_field_varint(6, int(weather_type))
    detail += pb_field_varint(7, int(cur_temp))
    detail += pb_field_varint(8, int(max_temp))
    detail += pb_field_varint(9, int(min_temp))
    if city:
        detail += pb_field_string(10, city)
    detail += pb_field_varint(12, int(aqi))
    detail += pb_field_varint(13, int(rain_prob))
    detail += pb_field_varint(14, int(humidity))
    detail += pb_field_varint(15, int(uv))
    detail += pb_field_varint(16, int(wind_speed))
    detail += pb_field_varint(17, int(wind_level))
    detail += pb_field_bool(21, True)  # location
    return (
        pb_field_varint(1, OPERATE_SET)
        + pb_field_bool(2, True)
        + pb_field_bytes(3, bytes(detail))
    )


def build_notify_push_payload(
    *,
    contact: str,
    content: str,
    app_name: str = "",
    app_id: str = "com.watchic.app",
    msg_id: str = "",
    remind_type: int = 14,  # 14 = Fitbeing (0 = NULL crashes watch firmware)
    notify_flag: int = 0,
    os_platform: int = 0,
) -> bytes:
    """protocol_message_notify_data (0x0113) — matches verified FitBeing capture."""
    out = bytearray()
    out += pb_field_varint(1, OPERATE_SET)
    out += pb_field_varint(2, int(os_platform))  # 0=ANDROID, 1=IOS
    out += pb_field_varint(3, int(notify_flag))  # 0=ALLOW, 1=SILENT, 2=CLOSE
    out += pb_field_varint(4, int(remind_type))
    if contact:
        out += pb_field_string(5, contact)
    if content:
        out += pb_field_string(6, content)
    if app_name:
        out += pb_field_string(7, app_name)
    if app_id:
        out += pb_field_string(8, app_id)
    if msg_id:
        out += pb_field_string(9, msg_id)
    return bytes(out)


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


SYNC_TYPE_NAMES: dict[int, str] = {
    0: "heart_rate",
    1: "stress",
    2: "spo2",
    3: "sleep",
    4: "workout",
    5: "activity",
    6: "swimming",
    7: "hrv",
    8: "noise",
    9: "body_energy",
    10: "respiratory_rate",
    11: "body_temperature",
    12: "psp_sleep",
    13: "af",
    14: "ppg_af",
    15: "core_temperature",
    16: "second_spo2",
    17: "activity_level",
    18: "eda_stress",
    19: "thermal_stress",
    20: "effort",
    21: "recover_rawdata",
}
SYNC_NAME_TO_TYPE: dict[str, int] = {v: k for k, v in SYNC_TYPE_NAMES.items()}


def build_health_sync_head_payload(
    sync_type: int,
    *,
    offset: int = 0,
    start: bool = True,
) -> bytes:
    """protocol_health_sync_head (0x010e)."""
    return (
        pb_field_varint(1, 0 if start else 1)  # 0=START_SYNC, 1=END_SYNC
        + pb_field_varint(2, int(sync_type))
        + pb_field_varint(3, int(offset))
    )


def decode_health_sync_head_reply(payload: bytes) -> dict[str, Any]:
    parsed = pb_decode(payload) or {}
    st = parsed.get(2, [None])[0]
    return {
        "sync_operate": "START_SYNC" if parsed.get(1, [0])[0] == 0 else "END_SYNC",
        "sync_type": st,
        "sync_type_name": SYNC_TYPE_NAMES.get(st, str(st)) if isinstance(st, int) else None,
        "data_offset": parsed.get(3, [0])[0],
        "data_size": parsed.get(4, [0])[0],
        "have_next": bool(parsed.get(5, [0])[0]),
        "raw_fields": pb_pretty(payload),
    }


def build_health_realtime_payload(operate: int = OPERATE_INQUIRE) -> bytes:
    """protocol_health_realtime_operate (0x0044)."""
    return pb_field_varint(1, int(operate))


def decode_health_realtime(payload: bytes) -> dict[str, Any]:
    parsed = pb_decode(payload) or {}
    return {
        "operate": parsed.get(1, [None])[0],
        "total_step": parsed.get(2, [0])[0],
        "total_exercise_min": parsed.get(3, [0])[0],
        "total_activity_calories": parsed.get(4, [0])[0],
        "total_distance": parsed.get(5, [0])[0],
        "spo2_value": parsed.get(6, [0])[0],
        "hrv_value": parsed.get(7, [0])[0],
        "stress_value": parsed.get(8, [0])[0],
    }


# ── Creek File Transfer Framing (0xD1..0xDC, from creek_upload.dart) ─────────

FILE_OP_START = 0xD1
FILE_OP_MIDDLE = 0xD2
FILE_OP_QUERY_INDEX = 0xD3
FILE_OP_END = 0xD4
FILE_OP_HELP = 0xD5
FILE_OP_NO_CRC_START = 0xD6
FILE_OP_NO_CRC_MIDDLE = 0xD7
FILE_OP_NO_CRC_END = 0xD8
FILE_OP_DOWN_START = 0xDA
FILE_OP_DOWN_MIDDLE = 0xDB
FILE_OP_DOWN_END = 0xDC

REMOTE_FILE_PATHS: dict[str, str] = {
    ".agnss": "/creek/offline.agnss",
    ".gnss": "/creek/offline.gnss",
    ".bin": "/creek/dial.bin",
    ".user_icon": "/creek/user.user_icon",
    ".track": "phone",
}


def build_file_query_offset(seq: int = 0) -> bytes:
    """Query current uploaded byte offset for resume (opcode 0xD3)."""
    return bytes([FILE_OP_QUERY_INDEX, seq & 0xFF])


def build_file_start_packet(
    remote_path: str,
    total_size: int,
    *,
    offset: int = 0,
    seq: int = 0,
    no_crc: bool = False,
) -> bytes:
    """Start file upload packet (opcode 0xD1 or 0xD6)."""
    op = FILE_OP_NO_CRC_START if no_crc else FILE_OP_START
    name_b = remote_path.encode("utf-8")
    return (
        bytes([op, seq & 0xFF])
        + struct.pack("<II", int(total_size), int(offset))
        + bytes([len(name_b)])
        + name_b
    )


def build_file_middle_packets(
    data: bytes,
    *,
    offset: int = 0,
    mtu: int = 244,
    no_crc: bool = False,
) -> list[bytes]:
    """Split file payload into middle data packets (opcode 0xD2 or 0xD7)."""
    op = FILE_OP_NO_CRC_MIDDLE if no_crc else FILE_OP_MIDDLE
    chunk_size = max(16, mtu - 2)
    out: list[bytes] = []
    pos = max(0, int(offset))
    seq = 1
    while pos < len(data):
        chunk = data[pos : pos + chunk_size]
        pos += len(chunk)
        out.append(bytes([op, seq & 0xFF]) + chunk)
        seq = (seq + 1) & 0xFF
    return out


def build_file_end_packet(
    data: bytes,
    *,
    status: int = 0,
    seq: int = 0,
    no_crc: bool = False,
) -> bytes:
    """Finish file upload packet (opcode 0xD4 or 0xD8) with CRC-16/CCITT-FALSE."""
    op = FILE_OP_NO_CRC_END if no_crc else FILE_OP_END
    crc = crc16_ccitt_false(data)
    return bytes([op, seq & 0xFF, status & 0xFF]) + struct.pack("<I", crc)


def plan_file_upload(
    local_bytes: bytes,
    remote_path: str,
    *,
    offset: int = 0,
    mtu: int = 244,
    no_crc: bool = False,
) -> dict[str, Any]:
    """Summarize and build all packets for a Creek file upload (without sending)."""
    start_pkt = build_file_start_packet(remote_path, len(local_bytes), offset=offset, no_crc=no_crc)
    mid_pkts = build_file_middle_packets(local_bytes, offset=offset, mtu=mtu, no_crc=no_crc)
    end_pkt = build_file_end_packet(local_bytes, no_crc=no_crc)
    return {
        "remote_path": remote_path,
        "total_bytes": len(local_bytes),
        "start_offset": offset,
        "crc16_ccitt_false": f"0x{crc16_ccitt_false(local_bytes):04x}",
        "packet_count": 1 + len(mid_pkts) + 1,
        "middle_chunks": len(mid_pkts),
        "start_hex": start_pkt.hex(),
        "end_hex": end_pkt.hex(),
        "first_chunk_hex": mid_pkts[0].hex() if mid_pkts else "",
    }


# ── Hidden / Engineering Commands (0x0006, 0x0020, 0x0021, 0x0026) ──────────

APP_LIST_NAMES: dict[int, str] = {
    0: "Activity",
    1: "Workout",
    2: "Exercise Log",
    3: "Heart Rate",
    4: "Sleep",
    5: "Temperature",
    6: "Stress",
    7: "SpO2",
    8: "Menstruation",
    9: "Take Photo",
    10: "Aerobic Energy",
    11: "Training Load",
    12: "Voice Memo",
    13: "Breathe",
    14: "Drink Water",
    15: "Alipay",
    16: "Calendar",
    17: "Alarms",
    18: "Timers",
    19: "Stopwatch",
    20: "Calculator",
    21: "Phone",
    22: "Compass",
    23: "Altitude / Baro",
    24: "Weather",
    25: "Camera Remote",
    26: "Music",
    27: "World Clock",
    28: "Find Phone",
    29: "Settings",
    30: "SOS",
    31: "TWS Connect",
    32: "QR Code",
    33: "Tomato Timer",
    34: "Prayer",
    35: "WhatsApp",
    36: "AI Translate",
    37: "NFC",
    38: "AI Plate",
    39: "Training Plan",
}

SYSTEM_ACTION_FIELDS: dict[str, int] = {
    "restart": 1,
    "powerOff": 2,
    "factoryReset": 3,
    "btInfoClean": 4,
    "airplaneMode": 5,
    "otaMode": 6,
}

LOG_TYPE_NAMES: dict[int, str] = {
    0: "NORMAL_LOG",
    1: "REBOOT_LOG",
    2: "COREDUMP_LOG",
}


def build_system_operate_payload(action: str) -> bytes:
    """protocol_system_operate (0x0006)."""
    fn = SYSTEM_ACTION_FIELDS.get(action)
    if fn is None:
        raise ValueError(f"Unknown system action {action!r}; choose from {sorted(SYSTEM_ACTION_FIELDS)}")
    return pb_field_bool(fn, True)


def build_log_operate_payload(log_type: int = 0, *, start: bool = True) -> bytes:
    """protocol_log_tran_operate (0x0020): log_type 0=NORMAL, 1=REBOOT, 2=COREDUMP."""
    return pb_field_varint(1, 0 if start else 1) + pb_field_varint(2, int(log_type))


def decode_packed_varints(buf: bytes) -> list[int]:
    out: list[int] = []
    pos = 0
    while pos < len(buf):
        try:
            val, pos = pb_read_varint(buf, pos)
            out.append(val)
        except Exception:
            break
    return out


def decode_app_list(payload: bytes) -> dict[str, Any]:
    """protocol_app_list_inquire_reply (0x0026) — field 4 is packed enum varints."""
    p = pb_decode(payload) or {}
    ids: list[int] = []
    for item in p.get(4, []):
        if isinstance(item, int):
            ids.append(item)
        elif isinstance(item, bytes):
            ids.extend(decode_packed_varints(item))
    return {
        "operate": p.get(1, [None])[0],
        "func_table": p.get(2, [None])[0],
        "support_show_num": p.get(3, [None])[0],
        "app_ids": ids,
        "apps": [APP_LIST_NAMES.get(i, f"app_{i}") for i in ids],
    }


def build_app_list_set_payload(app_ids: list[int]) -> bytes:
    """protocol_app_list set payload (0x0026) — packed varints in field 2."""
    packed = b"".join(pb_encode_varint(int(aid)) for aid in app_ids)
    return pb_field_varint(1, OPERATE_SET) + pb_field_bytes(2, packed)


def decode_sensor_versions(payload: bytes) -> dict[str, Any]:
    """protocol_sensor_rawdata_tran_inquire_reply (0x0021)."""
    p = pb_decode(payload) or {}
    ext = p[17][0].decode("utf-8", errors="replace") if 17 in p and isinstance(p[17][0], bytes) else ""
    return {
        "hr": p.get(2, [0])[0],
        "spo2": p.get(3, [0])[0],
        "stress": p.get(4, [0])[0],
        "hrv": p.get(5, [0])[0],
        "pedo": p.get(6, [0])[0],
        "calorie": p.get(7, [0])[0],
        "distance": p.get(8, [0])[0],
        "activity_level": p.get(9, [0])[0],
        "gesture": p.get(10, [0])[0],
        "wear": p.get(11, [0])[0],
        "noise": p.get(12, [0])[0],
        "sleep": p.get(14, [0])[0],
        "gnss": p.get(15, [0])[0],
        "ext": ext,
    }
