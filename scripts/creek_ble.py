#!/usr/bin/env python3
"""Direct BlueZ D-Bus BLE client for Zeblaze Btalk 3 GPS (Creek Wearable protocol).

Uses system `dbus` + `gi.repository.GLib` (no extra pip packages required).
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from creek_proto import (  # noqa: E402
    CMD_ALARM,
    CMD_DEVICE_INFO,
    CMD_DISTURB,
    CMD_FIND_PHONE,
    CMD_HEALTH,
    CMD_MTU,
    CMD_SCREEN,
    CMD_SPORT_TYPE,
    CMD_TABLE,
    CMD_TIME,
    CMD_USER_INFO,
    CMD_WATCH_DIAL,
    CREEK_RX_CHAR_UUID,
    CREEK_TX_CHAR_UUID,
    CreekFrame,
    FrameReassembler,
    build_frame,
    build_time_sync_payload,
    decode_device_info,
    decode_watch_dials,
    pb_pretty,
)

COMMANDS: dict[str, tuple[int, str]] = {
    "device-info": (CMD_DEVICE_INFO, "Read watch device info, MAC, GNSS, screen"),
    "mtu": (CMD_MTU, "Read negotiated BLE MTU payload size"),
    "table": (CMD_TABLE, "Read protocol function table"),
    "dials": (CMD_WATCH_DIAL, "List installed watch faces and free storage"),
    "health-sizes": (CMD_HEALTH, "Query pending health sync counts"),
    "sports": (CMD_SPORT_TYPE, "Read supported sport modes"),
    "screen": (CMD_SCREEN, "Inquire screen brightness / duration / wrist-raise"),
    "alarms": (CMD_ALARM, "Inquire configured alarms"),
    "disturb": (CMD_DISTURB, "Inquire Do Not Disturb settings"),
    "user-info": (CMD_USER_INFO, "Inquire profile / goals"),
    "sync-time": (CMD_TIME, "Sync watch date, time, and timezone offset"),
    "find-watch": (CMD_FIND_PHONE, "Ring / vibrate the watch"),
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
        dev.ConnectProfile("00000ff0-0000-1000-8000-00805f9b34fb")
        connected_here = True
        deadline = time.time() + 10
        while time.time() < deadline:
            if find_char_path(bus, mac, CREEK_TX_CHAR_UUID) and find_char_path(bus, mac, CREEK_RX_CHAR_UUID):
                break
            time.sleep(0.25)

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
    else:
        out["data"] = pb_pretty(frame.payload) if frame.payload else {}
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description="Direct BLE client for Creek Wearable / Btalk 3 GPS.")
    parser.add_argument("command", choices=(*COMMANDS.keys(), "raw"), help="Command to send")
    parser.add_argument("args", nargs="*", help="For 'raw': <hex_cmd_id> [hex_payload]")
    parser.add_argument("--mac", default="F4:4E:FD:A2:F2:6F", help="Watch BLE MAC address")
    parser.add_argument("--timeout", type=float, default=8.0, help="Response timeout (seconds)")
    cli = parser.parse_args()

    payload = b""
    if cli.command == "raw":
        if not cli.args:
            parser.error("'raw' requires <hex_cmd_id> [hex_payload]")
        cmd_id = int(cli.args[0], 16)
        payload = bytes.fromhex(cli.args[1]) if len(cli.args) > 1 else b""
    else:
        cmd_id = COMMANDS[cli.command][0]
        if cli.command == "sync-time":
            payload = build_time_sync_payload()
        elif cli.command == "find-watch":
            payload = b"\x08\x01"  # minimal inquire/start flag

    try:
        frame = send_command(cli.mac, cmd_id, payload, timeout=cli.timeout)
        print(json.dumps(format_frame(frame), indent=2, ensure_ascii=False))
    except Exception as exc:
        print(f"BLE error: {exc}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
