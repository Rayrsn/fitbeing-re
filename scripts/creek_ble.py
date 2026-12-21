#!/usr/bin/env python3
"""Cross-platform BLE client for Zeblaze Btalk 3 GPS (Creek Wearable protocol).

Backends:
- `bleak` (cross-platform: Windows, macOS, Linux — preferred when installed)
- `bluez` (Linux system `dbus` + `gi.repository.GLib` + `bluetoothctl` fallback)
"""

from __future__ import annotations

import argparse
import asyncio
import json
import sys
import time
from pathlib import Path


def _has_bleak() -> bool:
    try:
        import bleak  # noqa: F401
        return True
    except ImportError:
        return False


def _choose_backend(requested: str = "auto") -> str:
    if requested != "auto":
        return requested
    if _has_bleak():
        return "bleak"
    if sys.platform.startswith("linux"):
        return "bluez"
    raise RuntimeError(
        "No BLE backend available on this platform. Install bleak: pip install bleak"
    )


async def _bleak_send_command(
    mac: str,
    cmd_id: int,
    payload: bytes = b"",
    *,
    timeout: float = 8.0,
    seq: int = 1,
) -> CreekFrame:
    from bleak import BleakClient

    reassembler = FrameReassembler()
    loop = asyncio.get_running_loop()
    fut: asyncio.Future[CreekFrame] = loop.create_future()

    def on_notify(_sender: int, data: bytearray) -> None:
        if fut.done():
            return
        frame = reassembler.feed(bytes(data))
        if frame and (frame.cmd_id == cmd_id or frame.cmd_id == (cmd_id & 0xFF)):
            fut.set_result(frame)

    async with BleakClient(mac, timeout=timeout + 8.0) as client:
        await client.start_notify(CREEK_RX_CHAR_UUID, on_notify)
        try:
            for pkt in build_frame(cmd_id, payload, seq=seq):
                await client.write_gatt_char(CREEK_TX_CHAR_UUID, pkt, response=False)
                await asyncio.sleep(0.05)
            return await asyncio.wait_for(fut, timeout=timeout)
        finally:
            try:
                await client.stop_notify(CREEK_RX_CHAR_UUID)
            except Exception:
                pass


async def _bleak_stream_frames(
    mac: str,
    *,
    timeout: float = 30.0,
    send_cmd: tuple[int, bytes] | None = None,
    out_path: str | None = None,
) -> list[dict]:
    from bleak import BleakClient

    reassembler = FrameReassembler()
    collected: list[dict] = []
    fh = open(out_path, "a", encoding="utf-8") if out_path else None

    def on_notify(_sender: int, data: bytearray) -> None:
        frame = reassembler.feed(bytes(data))
        if not frame:
            return
        rec = format_frame(frame)
        rec["ts"] = time.time()
        collected.append(rec)
        line = json.dumps(rec, ensure_ascii=False)
        print(line, flush=True)
        if fh:
            fh.write(line + "\n")
            fh.flush()

    try:
        async with BleakClient(mac, timeout=15.0) as client:
            await client.start_notify(CREEK_RX_CHAR_UUID, on_notify)
            if send_cmd is not None:
                cmd_id, payload = send_cmd
                for pkt in build_frame(cmd_id, payload, seq=1):
                    await client.write_gatt_char(CREEK_TX_CHAR_UUID, pkt, response=False)
                    await asyncio.sleep(0.05)
            await asyncio.sleep(timeout)
            try:
                await client.stop_notify(CREEK_RX_CHAR_UUID)
            except Exception:
                pass
    finally:
        if fh:
            fh.close()
    return collected


async def _bleak_upload_packets(mac: str, packets: list[bytes]) -> None:
    from bleak import BleakClient

    async with BleakClient(mac, timeout=15.0) as client:
        for i, pkt in enumerate(packets, 1):
            await client.write_gatt_char(CREEK_TX_CHAR_UUID, pkt, response=False)
            await asyncio.sleep(0.015)
            if i % 50 == 0 or i == len(packets):
                print(f"Sent {i}/{len(packets)} packets", flush=True)

sys.path.insert(0, str(Path(__file__).resolve().parent))
from creek_proto import (  # noqa: E402
    CMD_ALARM,
    CMD_APP_LIST,
    CMD_DEVICE_INFO,
    CMD_DISTURB,
    CMD_FIND_PHONE,
    CMD_HEALTH,
    CMD_HEALTH_REALTIME,
    CMD_HEALTH_SYNC,
    CMD_LOG,
    CMD_MESSAGE,
    CMD_MTU,
    CMD_SCREEN,
    CMD_SENSOR,
    CMD_SPORT_TYPE,
    CMD_SYSTEM,
    CMD_TABLE,
    CMD_TIME,
    CMD_USER_INFO,
    CMD_WATCH_DIAL,
    CMD_WEATHER,
    CREEK_RX_CHAR_UUID,
    CREEK_TX_CHAR_UUID,
    LOG_TYPE_NAMES,
    REMOTE_FILE_PATHS,
    SYNC_NAME_TO_TYPE,
    SYSTEM_ACTION_FIELDS,
    CreekFrame,
    FrameReassembler,
    build_alarm_set_payload,
    build_app_list_set_payload,
    build_dial_delete_payload,
    build_dial_set_payload,
    build_disturb_set_payload,
    build_file_end_packet,
    build_file_middle_packets,
    build_file_query_offset,
    build_file_start_packet,
    build_find_watch_payload,
    build_frame,
    build_health_realtime_payload,
    build_health_sync_head_payload,
    build_log_operate_payload,
    build_notify_push_payload,
    build_screen_set_payload,
    build_system_operate_payload,
    build_time_sync_payload,
    build_weather_push_payload,
    decode_app_list,
    decode_device_info,
    decode_health_realtime,
    decode_health_sync_head_reply,
    decode_sensor_versions,
    decode_watch_dials,
    pb_pretty,
    plan_file_upload,
)

COMMANDS: dict[str, tuple[int, str]] = {
    "device-info": (CMD_DEVICE_INFO, "Read watch device info, MAC, GNSS, screen"),
    "mtu": (CMD_MTU, "Read negotiated BLE MTU payload size"),
    "table": (CMD_TABLE, "Read protocol function table"),
    "dials": (CMD_WATCH_DIAL, "List installed watch faces and free storage"),
    "health-sizes": (CMD_HEALTH, "Query pending health sync counts"),
    "health-realtime": (CMD_HEALTH_REALTIME, "Read live steps, calories, SpO2, HRV, stress"),
    "health-sync": (CMD_HEALTH_SYNC, "Request bulk health sync stream (0x010e)"),
    "listen": (0, "Listen for unsolicited events (0x0010/0x001d/0x0044)"),
    "upload-file": (0, "Upload .agnss / .bin / custom file via 0xD1..0xD4 framing"),
    "sports": (CMD_SPORT_TYPE, "Read supported sport modes"),
    "screen": (CMD_SCREEN, "Inquire screen brightness / duration / wrist-raise"),
    "alarms": (CMD_ALARM, "Inquire configured alarms"),
    "disturb": (CMD_DISTURB, "Inquire Do Not Disturb settings"),
    "user-info": (CMD_USER_INFO, "Inquire profile / goals"),
    "sync-time": (CMD_TIME, "Sync watch date, time, and timezone offset"),
    "find-watch": (CMD_FIND_PHONE, "Ring / vibrate the watch"),
    "set-screen": (CMD_SCREEN, "Set brightness / timeout / wrist-raise / AOD"),
    "set-dial": (CMD_WATCH_DIAL, "Switch active watch face by filename"),
    "delete-dial": (CMD_WATCH_DIAL, "Delete installed watch face by filename"),
    "set-alarm": (CMD_ALARM, "Set/update an alarm on the watch"),
    "set-disturb": (CMD_DISTURB, "Set Do Not Disturb switch / schedule"),
    "push-weather": (CMD_WEATHER, "Push current weather snapshot to watch"),
    "push-notify": (CMD_MESSAGE, "Send a test notification to watch"),
    "app-list": (CMD_APP_LIST, "Inquire watch launcher app list (0x0026)"),
    "set-app-list": (CMD_APP_LIST, "Set watch launcher app order (0x0026): comma-separated IDs"),
    "sensor-versions": (CMD_SENSOR, "Read firmware sensor algorithm versions (0x0021)"),
    "system": (CMD_SYSTEM, "Remote system op: restart/powerOff/factoryReset/btInfoClean/airplaneMode/otaMode"),
    "pull-log": (CMD_LOG, "Request firmware log (0=NORMAL, 1=REBOOT, 2=COREDUMP)"),
}


def find_char_path(bus, mac: str, target_uuid: str) -> str | None:
    import dbus

    om = dbus.Interface(bus.get_object("org.bluez", "/"), "org.freedesktop.DBus.ObjectManager")
    objects = om.GetManagedObjects()
    mac_part = mac.upper().replace(":", "_")
    for path, ifaces in objects.items():
        if mac_part not in str(path).upper():
            continue
        ch = ifaces.get("org.bluez.GattCharacteristic1")
        if ch and str(ch.get("UUID", "")).lower() == target_uuid.lower():
            return str(path)
    return None


def send_command(
    mac: str,
    cmd_id: int,
    payload: bytes = b"",
    *,
    timeout: float = 8.0,
    seq: int = 1,
) -> CreekFrame:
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
        import subprocess

        subprocess.run(["bluetoothctl", "le.connect", mac], check=True, capture_output=True)
        connected_here = True
        deadline = time.time() + 12
        while time.time() < deadline:
            if find_char_path(bus, mac, CREEK_TX_CHAR_UUID) and find_char_path(bus, mac, CREEK_RX_CHAR_UUID):
                break
            time.sleep(0.3)
        time.sleep(0.5)

    tx_path = find_char_path(bus, mac, CREEK_TX_CHAR_UUID)
    rx_path = find_char_path(bus, mac, CREEK_RX_CHAR_UUID)
    if not tx_path or not rx_path:
        raise RuntimeError(f"Creek GATT characteristics (00000001/00000002) not found on {mac}.")

    tx_char = dbus.Interface(bus.get_object("org.bluez", tx_path), "org.bluez.GattCharacteristic1")
    rx_char = dbus.Interface(bus.get_object("org.bluez", rx_path), "org.bluez.GattCharacteristic1")

    reassembler = FrameReassembler()
    result: list[CreekFrame] = []
    loop = GLib.MainLoop()

    def on_props_changed(iface, changed, invalidated, path=None):
        if path != rx_path or iface != "org.bluez.GattCharacteristic1":
            return
        val = changed.get("Value")
        if val is None:
            return
        raw = bytes(int(b) for b in val)
        frame = reassembler.feed(raw)
        if frame and (frame.cmd_id == cmd_id or frame.cmd_id == (cmd_id & 0xFF)):
            result.append(frame)
            loop.quit()

    sig = bus.add_signal_receiver(
        on_props_changed,
        dbus_interface="org.freedesktop.DBus.Properties",
        signal_name="PropertiesChanged",
        path=rx_path,
        path_keyword="path",
    )

    try:
        rx_char.StartNotify()
        packets = build_frame(cmd_id, payload, seq=seq)
        for pkt in packets:
            tx_char.WriteValue(
                dbus.Array([dbus.Byte(b) for b in pkt], signature="y"),
                {"type": dbus.String("command")},
            )
            time.sleep(0.05)

        def on_timeout():
            loop.quit()
            return False

        GLib.timeout_add(int(timeout * 1000), on_timeout)
        loop.run()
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

    if not result:
        raise TimeoutError(f"No reply for cmd 0x{cmd_id:04x} within {timeout}s.")
    return result[0]


def format_frame(frame: CreekFrame) -> dict:
    out = {
        "cmd_id": f"0x{frame.cmd_id:04x}",
        "seq": frame.seq,
        "len": frame.total_len,
        "unsupported": frame.reserved[2] == 1 if len(frame.reserved) >= 3 else False,
        "crc_valid": frame.crc_valid,
    }
    if out["unsupported"]:
        out["data"] = None
    elif frame.cmd_id == CMD_DEVICE_INFO:
        out["data"] = decode_device_info(frame.payload)
    elif frame.cmd_id == CMD_WATCH_DIAL:
        out["data"] = decode_watch_dials(frame.payload)
    elif frame.cmd_id == CMD_HEALTH_REALTIME:
        out["data"] = decode_health_realtime(frame.payload)
    elif frame.cmd_id == CMD_HEALTH_SYNC:
        out["data"] = decode_health_sync_head_reply(frame.payload)
    elif frame.cmd_id == CMD_SENSOR:
        out["data"] = decode_sensor_versions(frame.payload)
    elif frame.cmd_id == CMD_APP_LIST:
        out["data"] = decode_app_list(frame.payload)
    else:
        out["data"] = pb_pretty(frame.payload) if frame.payload else {}
    return out


def stream_frames(
    mac: str,
    *,
    timeout: float = 30.0,
    send_cmd: tuple[int, bytes] | None = None,
    out_path: str | None = None,
) -> list[dict]:
    """Subscribe to 0x0002 notifications and collect all Creek frames until timeout."""
    import dbus
    import dbus.mainloop.glib
    from gi.repository import GLib

    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    bus = dbus.SystemBus()
    dev_path = f"/org/bluez/hci0/dev_{mac.upper().replace(':', '_')}"
    dev = dbus.Interface(bus.get_object("org.bluez", dev_path), "org.bluez.Device1")

    connected_here = False
    try:
        props = dbus.Interface(bus.get_object("org.bluez", dev_path), "org.bluez.Device1")
        _ = props
        p_iface = dbus.Interface(bus.get_object("org.bluez", dev_path), "org.freedesktop.DBus.Properties")
        is_conn = bool(p_iface.Get("org.bluez.Device1", "Connected"))
    except Exception:
        is_conn = False

    if not is_conn:
        import subprocess

        subprocess.run(["bluetoothctl", "le.connect", mac], check=True, capture_output=True)
        connected_here = True
        deadline = time.time() + 12
        while time.time() < deadline:
            if find_char_path(bus, mac, CREEK_TX_CHAR_UUID) and find_char_path(bus, mac, CREEK_RX_CHAR_UUID):
                break
            time.sleep(0.3)
        time.sleep(0.5)

    tx_path = find_char_path(bus, mac, CREEK_TX_CHAR_UUID)
    rx_path = find_char_path(bus, mac, CREEK_RX_CHAR_UUID)
    if not tx_path or not rx_path:
        raise RuntimeError(f"Creek GATT characteristics (00000001/00000002) not found on {mac}.")

    tx_char = dbus.Interface(bus.get_object("org.bluez", tx_path), "org.bluez.GattCharacteristic1")
    rx_char = dbus.Interface(bus.get_object("org.bluez", rx_path), "org.bluez.GattCharacteristic1")

    reassembler = FrameReassembler()
    collected: list[dict] = []
    loop = GLib.MainLoop()
    fh = open(out_path, "a", encoding="utf-8") if out_path else None

    def on_props_changed(iface, changed, invalidated, path=None):
        if path != rx_path or iface != "org.bluez.GattCharacteristic1":
            return
        val = changed.get("Value")
        if val is None:
            return
        frame = reassembler.feed(bytes(int(b) for b in val))
        if not frame:
            return
        rec = format_frame(frame)
        rec["ts"] = time.time()
        collected.append(rec)
        line = json.dumps(rec, ensure_ascii=False)
        print(line, flush=True)
        if fh:
            fh.write(line + "\n")
            fh.flush()

    sig = bus.add_signal_receiver(
        on_props_changed,
        dbus_interface="org.freedesktop.DBus.Properties",
        signal_name="PropertiesChanged",
        path=rx_path,
        path_keyword="path",
    )

    try:
        rx_char.StartNotify()
        if send_cmd is not None:
            cmd_id, payload = send_cmd
            for pkt in build_frame(cmd_id, payload, seq=1):
                tx_char.WriteValue(
                    dbus.Array([dbus.Byte(b) for b in pkt], signature="y"),
                    {"type": dbus.String("command")},
                )
                time.sleep(0.05)

        def on_timeout():
            loop.quit()
            return False

        GLib.timeout_add(int(timeout * 1000), on_timeout)
        loop.run()
    finally:
        sig.remove()
        if fh:
            fh.close()
        try:
            rx_char.StopNotify()
        except Exception:
            pass
        if connected_here:
            try:
                dev.Disconnect()
            except Exception:
                pass
    return collected


def _parse_bool(val: str | None) -> bool | None:
    if val is None:
        return None
    v = val.strip().lower()
    if v in ("1", "true", "on", "yes"):
        return True
    if v in ("0", "false", "off", "no"):
        return False
    raise ValueError(f"Invalid boolean value: {val!r} (use on/off, true/false, 1/0)")


def _parse_repeat(val: str | None) -> list[bool]:
    if not val:
        return [False] * 7
    s = val.strip()
    if len(s) == 7 and all(c in "01" for c in s):
        return [c == "1" for c in s]
    days = [False] * 7
    mapping = {"mon": 0, "tue": 1, "wed": 2, "thu": 3, "fri": 4, "sat": 5, "sun": 6}
    for tok in s.lower().split(","):
        if tok in mapping:
            days[mapping[tok]] = True
    return days


def main() -> None:
    parser = argparse.ArgumentParser(description="Direct BLE client for Creek Wearable / Btalk 3 GPS.")
    parser.add_argument("command", choices=(*COMMANDS.keys(), "raw"), help="Command to send")
    parser.add_argument("args", nargs="*", help="For 'raw': <hex_cmd_id> [hex_payload]; for dials: <name>")
    parser.add_argument("--mac", default="F4:4E:FD:A2:F2:6F", help="Watch BLE MAC address")
    parser.add_argument("--backend", choices=("auto", "bleak", "bluez"), default="auto", help="BLE transport backend")
    parser.add_argument("--timeout", type=float, default=8.0, help="Response timeout (seconds)")
    parser.add_argument("--dry-run", action="store_true", help="Print encoded frame(s) without connecting")
    # set-screen options
    parser.add_argument("--level", type=int, help="Screen brightness (0-100)")
    parser.add_argument("--interval", type=int, help="Screen-on duration in seconds")
    parser.add_argument("--raise-wrist", help="Wake on wrist raise (on/off)")
    parser.add_argument("--aod", help="Always-on display (on/off)")
    parser.add_argument("--night-auto", help="Night auto brightness (on/off)")
    # set-alarm / set-disturb options
    parser.add_argument("--id", type=int, default=1, help="Alarm or DND item ID")
    parser.add_argument("--hour", type=int, default=7, help="Alarm hour (0-23)")
    parser.add_argument("--minute", type=int, default=0, help="Alarm minute (0-59)")
    parser.add_argument("--enabled", default="on", help="Enable/disable item (on/off)")
    parser.add_argument("--repeat", help="7-bit Mon..Sun mask (e.g. 1111100) or mon,wed,fri")
    parser.add_argument("--label", default="", help="Alarm label")
    parser.add_argument("--start", default="23:00", help="DND start HH:MM")
    parser.add_argument("--end", default="07:00", help="DND end HH:MM")
    parser.add_argument("--all-day", action="store_true", help="All-day DND")
    # push-weather options
    parser.add_argument("--temp", type=int, default=22, help="Current temperature (C)")
    parser.add_argument("--max-temp", type=int, default=26, help="Max temperature (C)")
    parser.add_argument("--min-temp", type=int, default=16, help="Min temperature (C)")
    parser.add_argument("--weather-type", type=int, default=32, help="weather_type enum (32=SUNNY)")
    parser.add_argument("--city", default="Local", help="City name")
    # push-notify options
    parser.add_argument("--title", default="FitBeing Test", help="Notification contact/title")
    parser.add_argument("--content", default="Hello from creek_ble.py", help="Notification body")
    parser.add_argument("--app-name", default="", help="Source app name (optional)")
    parser.add_argument("--remind-type", type=int, default=14, help="message_remind_type enum (14=Fitbeing, 34=OTHER; 0 crashes watch)")
    # health-sync / listen options
    parser.add_argument("--sync-type", default="activity", help="Sync type name or int (e.g. heart_rate, activity, sleep, 5)")
    parser.add_argument("--offset", type=int, default=0, help="Health sync or file upload byte offset")
    parser.add_argument("--out", help="Optional JSONL output file for health-sync / listen")
    # upload-file options
    parser.add_argument("--remote-path", help="Override target path on watch (e.g. /creek/offline.agnss)")
    parser.add_argument("--mtu", type=int, default=244, help="Negotiated BLE MTU payload size")
    parser.add_argument("--no-crc", action="store_true", help="Use 0xD6..0xD8 no-CRC file transfer opcodes")
    parser.add_argument("--apply", action="store_true", help="Actually transmit upload packets to watch (safety guard)")
    cli = parser.parse_args()

    payload = b""
    if cli.command == "raw":
        if not cli.args:
            parser.error("'raw' requires <hex_cmd_id> [hex_payload]")
        cmd_id = int(cli.args[0], 16)
        payload = bytes.fromhex(cli.args[1]) if len(cli.args) > 1 else b""
    else:
        cmd_id = COMMANDS[cli.command][0]
        if cli.command in ("screen", "health-sizes", "alarms", "disturb", "user-info", "mtu", "app-list", "sensor-versions"):
            payload = b"\x08\x01"  # operate = OPERATE_INQUIRE (1)
        elif cli.command == "system":
            if not cli.args or cli.args[0] not in SYSTEM_ACTION_FIELDS:
                parser.error(f"'system' requires one of {sorted(SYSTEM_ACTION_FIELDS)}")
            payload = build_system_operate_payload(cli.args[0])
        elif cli.command == "set-app-list":
            if not cli.args:
                parser.error("'set-app-list' requires comma-separated app IDs, e.g. 0,1,3,4,25")
            ids = [int(x.strip()) for x in cli.args[0].split(",") if x.strip()]
            payload = build_app_list_set_payload(ids)
        elif cli.command == "pull-log":
            lt = int(cli.args[0]) if cli.args else 0
            if lt not in LOG_TYPE_NAMES:
                parser.error("'pull-log' requires log type 0 (NORMAL), 1 (REBOOT), or 2 (COREDUMP)")
            payload = build_log_operate_payload(lt, start=True)
        elif cli.command == "sync-time":
            payload = build_time_sync_payload()
        elif cli.command == "find-watch":
            payload = build_find_watch_payload(start=_parse_bool(cli.enabled) is not False)
        elif cli.command == "set-screen":
            payload = build_screen_set_payload(
                level=cli.level,
                show_interval=cli.interval,
                raise_wrist=_parse_bool(cli.raise_wrist),
                aod_switch=_parse_bool(cli.aod),
                night_auto=_parse_bool(cli.night_auto),
            )
        elif cli.command == "set-dial":
            if not cli.args:
                parser.error("'set-dial' requires <dial_filename>")
            payload = build_dial_set_payload(cli.args[0])
        elif cli.command == "delete-dial":
            if not cli.args:
                parser.error("'delete-dial' requires <dial_filename>")
            payload = build_dial_delete_payload(cli.args[0])
        elif cli.command == "set-alarm":
            payload = build_alarm_set_payload(
                alarm_id=cli.id,
                hour=cli.hour,
                minute=cli.minute,
                enabled=_parse_bool(cli.enabled) is not False,
                repeat=_parse_repeat(cli.repeat),
                name=cli.label,
            )
        elif cli.command == "set-disturb":
            sh, sm = (int(x) for x in cli.start.split(":", 1))
            eh, em = (int(x) for x in cli.end.split(":", 1))
            payload = build_disturb_set_payload(
                enabled=_parse_bool(cli.enabled) is not False,
                start_hour=sh,
                start_minute=sm,
                end_hour=eh,
                end_minute=em,
                repeat=_parse_repeat(cli.repeat) if cli.repeat else None,
                disturb_id=cli.id,
                all_day=cli.all_day,
            )
        elif cli.command == "push-weather":
            payload = build_weather_push_payload(
                cur_temp=cli.temp,
                max_temp=cli.max_temp,
                min_temp=cli.min_temp,
                weather_type=cli.weather_type,
                city=cli.city,
            )
        elif cli.command == "push-notify":
            payload = build_notify_push_payload(
                contact=cli.title,
                content=cli.content,
                app_name=cli.app_name,
                remind_type=cli.remind_type,
            )
        elif cli.command == "health-realtime":
            payload = build_health_realtime_payload()
        elif cli.command == "health-sync":
            st = (
                int(cli.sync_type)
                if str(cli.sync_type).isdigit()
                else SYNC_NAME_TO_TYPE.get(cli.sync_type.lower())
            )
            if st is None:
                parser.error(f"Unknown --sync-type {cli.sync_type!r}; choose from {sorted(SYNC_NAME_TO_TYPE)}")
            payload = build_health_sync_head_payload(st, offset=cli.offset, start=True)

    if cli.command == "upload-file":
        if not cli.args:
            parser.error("'upload-file' requires <local_file_path>")
        local_path = Path(cli.args[0])
        if not local_path.is_file():
            parser.error(f"File not found: {local_path}")
        if local_path.suffix.lower() in (".ota", ".zip") and not cli.remote_path:
            parser.error("Refusing implicit firmware (.ota/.zip) upload; inspect framing with --remote-path and --dry-run only.")
        remote = cli.remote_path or REMOTE_FILE_PATHS.get(local_path.suffix.lower(), f"/creek/{local_path.name}")
        data = local_path.read_bytes()
        plan = plan_file_upload(data, remote, offset=cli.offset, mtu=cli.mtu, no_crc=cli.no_crc)
        plan["query_offset_hex"] = build_file_query_offset().hex()
        if cli.dry_run or not cli.apply:
            plan["note"] = "Dry-run only. Re-run with --apply when connected to transmit over BLE."
            print(json.dumps(plan, indent=2))
            return
        try:
            backend = _choose_backend(cli.backend)
            all_pkts = [
                build_file_start_packet(remote, len(data), offset=cli.offset, no_crc=cli.no_crc),
                *build_file_middle_packets(data, offset=cli.offset, mtu=cli.mtu, no_crc=cli.no_crc),
                build_file_end_packet(data, no_crc=cli.no_crc),
            ]
            if backend == "bleak":
                asyncio.run(_bleak_upload_packets(cli.mac, all_pkts))
            else:
                import dbus

                bus = dbus.SystemBus()
                tx_path = find_char_path(bus, cli.mac, CREEK_TX_CHAR_UUID)
                if not tx_path:
                    raise RuntimeError(f"Creek TX characteristic not found on {cli.mac}. Connect LE first.")
                tx_char = dbus.Interface(bus.get_object("org.bluez", tx_path), "org.bluez.GattCharacteristic1")
                for i, pkt in enumerate(all_pkts, 1):
                    tx_char.WriteValue(
                        dbus.Array([dbus.Byte(b) for b in pkt], signature="y"),
                        {"type": dbus.String("command")},
                    )
                    time.sleep(0.015)
                    if i % 50 == 0 or i == len(all_pkts):
                        print(f"Sent {i}/{len(all_pkts)} packets", flush=True)
            print(json.dumps({"uploaded": True, **plan}, indent=2))
        except Exception as exc:
            print(f"BLE upload error: {exc}", file=sys.stderr)
            sys.exit(1)
        return

    if cli.command == "listen" and not cli.dry_run:
        try:
            if _choose_backend(cli.backend) == "bleak":
                asyncio.run(_bleak_stream_frames(cli.mac, timeout=cli.timeout, out_path=cli.out))
            else:
                stream_frames(cli.mac, timeout=cli.timeout, out_path=cli.out)
        except Exception as exc:
            print(f"BLE error: {exc}", file=sys.stderr)
            sys.exit(1)
        return

    if cli.command == "health-sync" and not cli.dry_run:
        try:
            if _choose_backend(cli.backend) == "bleak":
                asyncio.run(
                    _bleak_stream_frames(cli.mac, timeout=cli.timeout, send_cmd=(cmd_id, payload), out_path=cli.out)
                )
            else:
                stream_frames(cli.mac, timeout=cli.timeout, send_cmd=(cmd_id, payload), out_path=cli.out)
        except Exception as exc:
            print(f"BLE error: {exc}", file=sys.stderr)
            sys.exit(1)
        return

    if cli.dry_run:
        packets = build_frame(cmd_id, payload, seq=1)
        print(
            json.dumps(
                {
                    "command": cli.command,
                    "cmd_id": f"0x{cmd_id:04x}",
                    "payload_len": len(payload),
                    "payload_hex": payload.hex(),
                    "decoded": pb_pretty(payload) if payload else {},
                    "packets": [p.hex() for p in packets],
                },
                indent=2,
                ensure_ascii=False,
            )
        )
        return

    try:
        if _choose_backend(cli.backend) == "bleak":
            frame = asyncio.run(_bleak_send_command(cli.mac, cmd_id, payload, timeout=cli.timeout))
        else:
            frame = send_command(cli.mac, cmd_id, payload, timeout=cli.timeout)
        print(json.dumps(format_frame(frame), indent=2, ensure_ascii=False))
    except Exception as exc:
        print(f"BLE error: {exc}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
