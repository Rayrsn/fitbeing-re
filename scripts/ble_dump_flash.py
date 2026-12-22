#!/usr/bin/env python3
"""BLE receiver for the patched Zeblaze Btalk 3 GPS (v1.0.6) flash-dumper firmware.

Triggers `CMD 0x0020` (`protocol_log_tran_operate`) with field 1 = `op`:
  * `op = 0` (`--part-table`): stream 0x300 bytes of `g_part_table`, save & print entries
  * `op = 1` (stop): sent on Ctrl-C / abort cleanup
  * `op >= 2` (`--part <id>`): stream external SPI NOR partition `part_id == id` to file

Wire notifications on RX (`00000002-0000-1000-8000-00805f9b34fb`) verified from firmware:
  * Data chunk: `[0xDB][seq][payload...]`  (up to 240 payload bytes per chunk)
  * End frame:  `[0xDC][seq][err_i32_le]`  (6 bytes total)
  (The 2-byte internal ring-buffer length prefix is stripped by the watch before notify.)

This script only reads data over BLE; it never flashes firmware.
"""

from __future__ import annotations

import argparse
import asyncio
import collections
import json
import struct
import sys
import time
from pathlib import Path
from typing import BinaryIO

sys.path.insert(0, str(Path(__file__).resolve().parent))
from creek_ble import _choose_backend, find_char_path  # noqa: E402
from creek_proto import (  # noqa: E402
    CMD_DEVICE_INFO,
    CMD_FIND_PHONE,
    CMD_LOG,
    CREEK_RX_CHAR_UUID,
    CREEK_TX_CHAR_UUID,
    FILE_OP_DOWN_END,
    FILE_OP_DOWN_MIDDLE,
    FrameReassembler,
    build_find_watch_payload,
    build_frame,
    pb_field_varint,
)

DEFAULT_MAC = "F4:4E:FD:A2:F2:6F"
PART_TABLE_SIZE = 0x300
PART_HEADER_SIZE = 0x10
PART_ENTRY_SIZE = 0x18
MAX_PART_ENTRIES = 30

WORKER_ERR_NAMES: dict[int, str] = {
    0: "OK",
    -2: "ENOENT (missing g_part_table or partition id)",
    -4: "EINTR (upload callback returned 0 / aborted)",
    -5: "EIO (SPI NOR read failed)",
    -19: "ENODEV (spi_flash device pointer is NULL)",
    -22: "EINVAL (NULL upload callback)",
}


def build_dump_packets(op: int, *, seq: int = 1) -> list[bytes]:
    """Encode CMD 0x0020 with protobuf field 1 (log_operate) = op."""
    payload = pb_field_varint(1, int(op))
    return build_frame(CMD_LOG, payload, seq=seq)


def parse_part_table(data: bytes) -> dict:
    """Decode Actions partition table blob (0x10 header + 0x18-byte entries)."""
    header = data[:PART_HEADER_SIZE]
    entries: list[dict] = []
    for idx in range(MAX_PART_ENTRIES):
        off = PART_HEADER_SIZE + idx * PART_ENTRY_SIZE
        if off + PART_ENTRY_SIZE > len(data):
            break
        raw = data[off : off + PART_ENTRY_SIZE]
        if all(b == 0x00 for b in raw) or all(b == 0xFF for b in raw):
            continue
        name_bytes = raw[0:8]
        name_clean = name_bytes.split(b"\x00", 1)[0]
        if name_clean and all(32 <= b < 127 for b in name_clean):
            name = name_clean.decode("ascii")
        else:
            name = ""
        part_type = raw[8]
        part_id = raw[9]
        flags = raw[10]
        reserved = raw[11]
        nor_offset, size, extra = struct.unpack_from("<III", raw, 12)
        entries.append(
            {
                "index": idx,
                "offset_in_table": f"0x{off:03x}",
                "name": name,
                "name_hex": name_bytes.hex(),
                "type": part_type,
                "id": part_id,
                "flags": f"0x{flags:02x}",
                "mirror_id": flags & 0x0F,
                "storage_id": (flags >> 4) & 0x0F,
                "reserved": f"0x{reserved:02x}",
                "nor_offset": nor_offset,
                "size": size,
                "extra": f"0x{extra:08x}",
            }
        )
    return {
        "total_bytes": len(data),
        "header_hex": header.hex(),
        "entries": entries,
    }


def print_part_table(parsed: dict) -> None:
    print(f"Partition table ({parsed['total_bytes']} bytes), header={parsed['header_hex']}")
    print(
        f"{'Idx':>3}  {'ID':>3}  {'Type':>4}  {'Flags':>5}  {'Mir':>3}  {'Sto':>3}  "
        f"{'NOR Offset':>10}  {'Size':>10}  {'Name / raw[0:8]'}"
    )
    print("-" * 82)
    for e in parsed["entries"]:
        label = e["name"] if e["name"] else e["name_hex"]
        print(
            f"{e['index']:>3}  {e['id']:>3}  {e['type']:>4}  {e['flags']:>5}  "
            f"{e['mirror_id']:>3}  {e['storage_id']:>3}  "
            f"0x{e['nor_offset']:08x}  0x{e['size']:08x}  {label}"
        )


class DumpState:
    """Tracks incoming 0xDB data chunks, 0xDC completion, and sequence continuity."""

    def __init__(self, out_fh: BinaryIO, *, quiet: bool = False, expected_size: int | None = None) -> None:
        self.out_fh = out_fh
        self.quiet = quiet
        self.expected_size = expected_size
        self.reassembler = FrameReassembler()
        self.chunks = 0
        self.dups_ignored = 0
        self.bytes_written = 0
        self.last_seq: int | None = None
        self.last_payload: bytes | None = None
        self.seq_gaps = 0
        self.done = False
        self.end_err: int | None = None
        self.end_seq: int | None = None
        self.ack_status: list[dict] = []
        self.t_start = time.monotonic()
        self.t_first_rx: float | None = None
        self.t_last_log = self.t_start
        self.t_expected_met: float | None = None
        self.samples: collections.deque[tuple[float, int]] = collections.deque()

    def rolling_kbps(self, now: float | None = None, window_s: float = 5.0) -> float | None:
        """Return rolling RX throughput in KiB/s over the last `window_s` seconds."""
        if self.t_first_rx is None:
            return None
        now = time.monotonic() if now is None else now
        if now - self.t_first_rx < window_s:
            return None
        cutoff = now - window_s
        while self.samples and self.samples[0][0] < cutoff:
            self.samples.popleft()
        total = sum(n for _, n in self.samples)
        return (total / 1024.0) / window_s

    def feed(self, raw: bytes) -> bool:
        """Process one BLE RX notification. Returns True when 0xDC end frame arrives."""
        if not raw:
            return False
        op = raw[0]
        if op == FILE_OP_DOWN_MIDDLE and len(raw) >= 2:
            seq = raw[1]
            payload = raw[2:]
            if self.last_seq == seq and self.last_payload == payload:
                self.dups_ignored += 1
                return False
            expected = 0 if self.last_seq is None else ((self.last_seq + 1) & 0xFF)
            if seq != expected:
                gap = (seq - expected) & 0xFF
                self.seq_gaps += 1
                print(
                    f"\n[WARN] seq gap: expected {expected}, got {seq} (skipped ~{gap} pkt(s))",
                    file=sys.stderr,
                    flush=True,
                )
            self.last_seq = seq
            self.last_payload = payload
            self.out_fh.write(payload)
            self.chunks += 1
            self.bytes_written += len(payload)
            now = time.monotonic()
            if self.t_first_rx is None:
                self.t_first_rx = now
            self.samples.append((now, len(payload)))
            if self.expected_size is not None and self.bytes_written >= self.expected_size and self.t_expected_met is None:
                self.t_expected_met = now
            if not self.quiet and (now - self.t_last_log >= 0.5 or self.chunks == 1):
                elapsed = max(now - self.t_start, 1e-6)
                rate = (self.bytes_written / 1024.0) / elapsed
                r_rate = self.rolling_kbps(now)
                r_txt = f", cur={r_rate:.2f}" if r_rate is not None else ""
                print(
                    f"\rRX: {self.bytes_written} bytes ({self.chunks} chunks, "
                    f"{rate:.2f} KiB/s{r_txt}, gaps={self.seq_gaps})",
                    end="",
                    flush=True,
                )
                self.t_last_log = now
            if self.chunks % 32 == 0:
                self.out_fh.flush()
            return False

        if op == FILE_OP_DOWN_END and len(raw) >= 6:
            self.end_seq = raw[1]
            self.end_err = struct.unpack_from("<i", raw, 2)[0]
            self.done = True
            self.out_fh.flush()
            if not self.quiet:
                elapsed = max(time.monotonic() - self.t_start, 1e-6)
                rate = (self.bytes_written / 1024.0) / elapsed
                err_desc = WORKER_ERR_NAMES.get(self.end_err, f"unknown ({self.end_err})")
                print(
                    f"\rRX: {self.bytes_written} bytes ({self.chunks} chunks, "
                    f"{rate:.2f} KiB/s, gaps={self.seq_gaps}, dups={self.dups_ignored}) — "
                    f"END seq={self.end_seq} err={self.end_err} [{err_desc}]",
                    flush=True,
                )
            return True

        if op == 0xDA and len(raw) >= 2:
            if not self.quiet:
                print(f"[START] 0xDA seq={raw[1]} len={len(raw)-2}", flush=True)
            return False

        frame = self.reassembler.feed(raw)
        if frame is not None:
            info = {
                "cmd_id": f"0x{frame.cmd_id:04x}",
                "seq": frame.seq,
                "reserved": frame.reserved.hex(),
                "payload_hex": frame.payload.hex(),
                "crc_valid": frame.crc_valid,
            }
            self.ack_status.append(info)
            if not self.quiet:
                print(f"\n[ACK] {json.dumps(info)}", flush=True)
        return False


async def _run_bleak(
    mac: str,
    op: int,
    state: DumpState,
    *,
    timeout: float,
    idle_timeout: float,
    wake_below_kbps: float = 0.0,
    wake_cmd: str = "ping",
    wake_cooldown: float = 20.0,
) -> None:
    from bleak import BleakClient

    done_evt = asyncio.Event()
    last_rx = [time.monotonic()]
    last_wake = [0.0]
    wake_seq = [10]

    def on_notify(_sender: int, data: bytearray) -> None:
        last_rx[0] = time.monotonic()
        if state.feed(bytes(data)):
            done_evt.set()

    async def send_op(value: int, seq: int) -> None:
        for pkt in build_dump_packets(value, seq=seq):
            await client.write_gatt_char(CREEK_TX_CHAR_UUID, pkt, response=False)
            await asyncio.sleep(0.05)

    async def send_wake() -> None:
        wake_seq[0] = (wake_seq[0] + 1) & 0x7F or 10
        seq = wake_seq[0]
        if wake_cmd == "find":
            for pkt in build_frame(CMD_FIND_PHONE, build_find_watch_payload(start=True), seq=seq):
                await client.write_gatt_char(CREEK_TX_CHAR_UUID, pkt, response=False)
            await asyncio.sleep(0.3)
            for pkt in build_frame(CMD_FIND_PHONE, build_find_watch_payload(start=False), seq=(seq + 1) & 0x7F):
                await client.write_gatt_char(CREEK_TX_CHAR_UUID, pkt, response=False)
        elif wake_cmd == "ping":
            for pkt in build_frame(CMD_DEVICE_INFO, b"", seq=seq):
                await client.write_gatt_char(CREEK_TX_CHAR_UUID, pkt, response=False)

    async with BleakClient(mac, timeout=20.0) as client:
        await client.start_notify(CREEK_RX_CHAR_UUID, on_notify)
        sent_stop = False
        try:
            await send_op(op, seq=1)
            deadline = time.monotonic() + timeout
            while not done_evt.is_set():
                now = time.monotonic()
                if state.t_expected_met is not None and now - state.t_expected_met >= 2.0:
                    if not state.quiet:
                        print(
                            f"\n[INFO] Expected {state.expected_size} B received (0xDC omitted); finishing.",
                            flush=True,
                        )
                    state.done = True
                    state.end_err = 0
                    break
                if wake_below_kbps > 0 and wake_cmd != "none" and state.t_expected_met is None:
                    cur_rate = state.rolling_kbps(now)
                    if (
                        cur_rate is not None
                        and cur_rate < wake_below_kbps
                        and (now - state.t_first_rx >= 8.0)
                        and (now - last_wake[0] >= wake_cooldown)
                    ):
                        last_wake[0] = now
                        print(
                            f"\n[WAKE] cur={cur_rate:.2f} KiB/s < {wake_below_kbps:.2f} -> sending '{wake_cmd}'",
                            flush=True,
                        )
                        asyncio.create_task(send_wake())
                if now >= deadline:
                    raise TimeoutError(f"Overall timeout ({timeout}s) waiting for 0xDC end frame.")
                if now - last_rx[0] >= idle_timeout:
                    raise TimeoutError(
                        f"No BLE notifications for {idle_timeout}s "
                        f"(received {state.bytes_written} bytes in {state.chunks} chunks)."
                    )
                await asyncio.sleep(0.05)
        except (KeyboardInterrupt, asyncio.CancelledError, TimeoutError):
            if not state.done and not sent_stop:
                try:
                    print("\nSending stop (op=1)...", file=sys.stderr, flush=True)
                    await send_op(1, seq=2)
                    sent_stop = True
                    await asyncio.sleep(0.2)
                except Exception:
                    pass
            raise
        finally:
            try:
                await client.stop_notify(CREEK_RX_CHAR_UUID)
            except Exception:
                pass


def _run_bluez(
    mac: str,
    op: int,
    state: DumpState,
    *,
    timeout: float,
    idle_timeout: float,
    wake_below_kbps: float = 0.0,
    wake_cmd: str = "ping",
    wake_cooldown: float = 20.0,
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
        import subprocess

        res = subprocess.run(["bluetoothctl", "le.connect", mac], capture_output=True, text=True)
        if res.returncode != 0:
            subprocess.run(["bluetoothctl", "--timeout", "6", "scan", "on"], capture_output=True, text=True)
            subprocess.run(["bluetoothctl", "le.connect", mac], check=True, capture_output=True)
        connected_here = True
        deadline = time.time() + 12.0
        while time.time() < deadline:
            if find_char_path(bus, mac, CREEK_TX_CHAR_UUID) and find_char_path(bus, mac, CREEK_RX_CHAR_UUID):
                break
            time.sleep(0.3)
        time.sleep(0.5)

    tx_path = find_char_path(bus, mac, CREEK_TX_CHAR_UUID)
    rx_path = find_char_path(bus, mac, CREEK_RX_CHAR_UUID)
    if not tx_path or not rx_path:
        raise RuntimeError(f"Creek GATT characteristics not found on {mac}.")

    tx_char = dbus.Interface(bus.get_object("org.bluez", tx_path), "org.bluez.GattCharacteristic1")
    rx_char = dbus.Interface(bus.get_object("org.bluez", rx_path), "org.bluez.GattCharacteristic1")

    loop = GLib.MainLoop()
    start_t = time.monotonic()
    last_rx = [start_t]
    last_wake = [0.0]
    wake_seq = [10]
    timed_out: list[str] = []

    def write_raw(pkt: bytes) -> None:
        tx_char.WriteValue(
            dbus.Array([dbus.Byte(b) for b in pkt], signature="y"),
            {"type": dbus.String("command")},
        )

    def send_op(value: int, seq: int) -> None:
        for pkt in build_dump_packets(value, seq=seq):
            write_raw(pkt)
            time.sleep(0.05)

    def trigger_wake(cur_rate: float) -> None:
        wake_seq[0] = (wake_seq[0] + 1) & 0x7F or 10
        seq = wake_seq[0]
        print(
            f"\n[WAKE] cur={cur_rate:.2f} KiB/s < {wake_below_kbps:.2f} -> sending '{wake_cmd}'",
            flush=True,
        )
        try:
            if wake_cmd == "find":
                for pkt in build_frame(CMD_FIND_PHONE, build_find_watch_payload(start=True), seq=seq):
                    write_raw(pkt)

                def stop_find() -> bool:
                    try:
                        for p in build_frame(
                            CMD_FIND_PHONE, build_find_watch_payload(start=False), seq=(seq + 1) & 0x7F
                        ):
                            write_raw(p)
                    except Exception:
                        pass
                    return False

                GLib.timeout_add(300, stop_find)
            elif wake_cmd == "ping":
                for pkt in build_frame(CMD_DEVICE_INFO, b"", seq=seq):
                    write_raw(pkt)
        except Exception as exc:
            print(f"\n[WAKE] failed: {exc}", file=sys.stderr, flush=True)

    def on_props_changed(iface, changed, _invalidated, path=None):
        if path != rx_path or iface != "org.bluez.GattCharacteristic1":
            return
        val = changed.get("Value")
        if val is None:
            return
        last_rx[0] = time.monotonic()
        if state.feed(bytes(int(b) for b in val)):
            loop.quit()

    def on_tick() -> bool:
        now = time.monotonic()
        if state.done:
            loop.quit()
            return False
        if state.t_expected_met is not None and now - state.t_expected_met >= 2.0:
            if not state.quiet:
                print(
                    f"\n[INFO] Expected {state.expected_size} B received (0xDC omitted); finishing.",
                    flush=True,
                )
            state.done = True
            state.end_err = 0
            loop.quit()
            return False
        if wake_below_kbps > 0 and wake_cmd != "none" and state.t_expected_met is None and state.t_first_rx is not None:
            cur_rate = state.rolling_kbps(now)
            if (
                cur_rate is not None
                and cur_rate < wake_below_kbps
                and (now - state.t_first_rx >= 8.0)
                and (now - last_wake[0] >= wake_cooldown)
            ):
                last_wake[0] = now
                trigger_wake(cur_rate)
        if now - start_t >= timeout:
            timed_out.append(f"Overall timeout ({timeout}s) waiting for 0xDC end frame.")
            loop.quit()
            return False
        if now - last_rx[0] >= idle_timeout:
            timed_out.append(
                f"No BLE notifications for {idle_timeout}s "
                f"(received {state.bytes_written} bytes in {state.chunks} chunks)."
            )
            loop.quit()
            return False
        return True

    sig = bus.add_signal_receiver(
        on_props_changed,
        dbus_interface="org.freedesktop.DBus.Properties",
        signal_name="PropertiesChanged",
        path=rx_path,
        path_keyword="path",
    )
    try:
        rx_char.StartNotify()
        time.sleep(0.25)
        ctx = GLib.MainContext.default()
        while ctx.pending():
            ctx.iteration(False)
        send_op(op, seq=1)
        GLib.timeout_add(200, on_tick)
        loop.run()
        if timed_out:
            raise TimeoutError(timed_out[0])
    except (KeyboardInterrupt, TimeoutError):
        if not state.done:
            try:
                print("\nSending stop (op=1)...", file=sys.stderr, flush=True)
                send_op(1, seq=2)
                time.sleep(0.2)
            except Exception:
                pass
        raise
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
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--part-table",
        action="store_true",
        help="Dump 0x300-byte g_part_table (op=0), save binary, and print parsed entries",
    )
    mode.add_argument(
        "--part",
        type=int,
        metavar="ID",
        help="Dump SPI NOR partition with part_id=ID (ID >= 2)",
    )
    mode.add_argument(
        "--stop",
        action="store_true",
        help="Send stop command (op=1) to abort any active transfer",
    )
    mode.add_argument(
        "--parse-part-table",
        type=Path,
        metavar="FILE",
        help="Parse and display a previously saved part_table.bin without connecting",
    )

    parser.add_argument("--mac", default=DEFAULT_MAC, help=f"Watch BLE MAC (default: {DEFAULT_MAC})")
    parser.add_argument(
        "--backend",
        choices=("auto", "bleak", "bluez"),
        default="auto",
        help="BLE transport backend",
    )
    parser.add_argument(
        "--out",
        type=Path,
        help="Output path (default: part_table.bin for --part-table, part_<id>.bin for --part)",
    )
    parser.add_argument("--timeout", type=float, default=600.0, help="Overall timeout in seconds")
    parser.add_argument("--idle-timeout", type=float, default=15.0, help="Idle notification timeout in seconds")
    parser.add_argument(
        "--expected-size",
        type=int,
        help="Expected partition byte count; finishes 2s after reaching it if 0xDC is omitted",
    )
    parser.add_argument(
        "--wake-below-kbps",
        type=float,
        default=0.0,
        help="Send a wake command if 5s rolling rate drops below this KiB/s (0=disabled)",
    )
    parser.add_argument(
        "--wake-cmd",
        choices=("ping", "find", "none"),
        default="ping",
        help="Wake command: 'ping' (read-only 0x0001), 'find' (0x0018 300ms pulse to wake screen), or 'none'",
    )
    parser.add_argument(
        "--wake-cooldown",
        type=float,
        default=20.0,
        help="Minimum seconds between wake commands",
    )
    parser.add_argument("--dry-run", action="store_true", help="Print encoded CMD 0x0020 frame(s) without connecting")
    parser.add_argument("--json", action="store_true", help="Print parsed partition table / summary as JSON")
    parser.add_argument("--quiet", action="store_true", help="Suppress live progress line")
    args = parser.parse_args()

    if args.parse_part_table is not None:
        parsed = parse_part_table(args.parse_part_table.read_bytes())
        if args.json:
            print(json.dumps(parsed, indent=2))
        else:
            print_part_table(parsed)
        return 0

    if args.part_table:
        op = 0
        out_path = args.out or Path("part_table.bin")
    elif args.stop:
        op = 1
        out_path = args.out
    else:
        if args.part < 2:
            parser.error("--part ID must be >= 2 (use --part-table for op=0 and --stop for op=1)")
        op = args.part
        out_path = args.out or Path(f"part_{op}.bin")

    tx_packets = build_dump_packets(op, seq=1)
    stop_packets = build_dump_packets(1, seq=2)

    if args.dry_run:
        info = {
            "cmd_id": f"0x{CMD_LOG:04x}",
            "op": op,
            "out": str(out_path) if out_path else None,
            "tx_packets": [p.hex() for p in tx_packets],
            "stop_packets": [p.hex() for p in stop_packets],
        }
        print(json.dumps(info, indent=2))
        return 0

    backend = _choose_backend(args.backend)
    if args.stop:
        import io

        state = DumpState(io.BytesIO(), quiet=args.quiet)
        if backend == "bleak":
            asyncio.run(_run_bleak(args.mac, 1, state, timeout=5.0, idle_timeout=2.0))
        else:
            _run_bluez(args.mac, 1, state, timeout=5.0, idle_timeout=2.0)
        return 0

    assert out_path is not None
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with out_path.open("wb") as fh:
        state = DumpState(fh, quiet=args.quiet, expected_size=args.expected_size)
        try:
            if backend == "bleak":
                asyncio.run(
                    _run_bleak(
                        args.mac,
                        op,
                        state,
                        timeout=args.timeout,
                        idle_timeout=args.idle_timeout,
                        wake_below_kbps=args.wake_below_kbps,
                        wake_cmd=args.wake_cmd,
                        wake_cooldown=args.wake_cooldown,
                    )
                )
            else:
                _run_bluez(
                    args.mac,
                    op,
                    state,
                    timeout=args.timeout,
                    idle_timeout=args.idle_timeout,
                    wake_below_kbps=args.wake_below_kbps,
                    wake_cmd=args.wake_cmd,
                    wake_cooldown=args.wake_cooldown,
                )
        except KeyboardInterrupt:
            print(
                f"\nInterrupted after {state.bytes_written} bytes -> {out_path}",
                file=sys.stderr,
            )
            return 130
        except Exception as exc:
            print(f"\nBLE dump error: {exc}", file=sys.stderr)
            return 1

    if state.end_err != 0:
        err_desc = WORKER_ERR_NAMES.get(state.end_err or 0, "unknown")
        print(
            f"Dump failed: err={state.end_err} ({err_desc}), wrote {state.bytes_written} bytes to {out_path}",
            file=sys.stderr,
        )
        return 2

    if args.part_table:
        raw_table = out_path.read_bytes()
        parsed = parse_part_table(raw_table)
        if args.json:
            print(json.dumps({"saved": str(out_path), "seq_gaps": state.seq_gaps, **parsed}, indent=2))
        else:
            print(f"Saved partition table to {out_path} ({len(raw_table)} bytes, gaps={state.seq_gaps})")
            print_part_table(parsed)
    else:
        summary = {
            "saved": str(out_path),
            "op": op,
            "bytes": state.bytes_written,
            "chunks": state.chunks,
            "seq_gaps": state.seq_gaps,
            "end_err": state.end_err,
        }
        if args.json:
            print(json.dumps(summary, indent=2))
        else:
            print(
                f"Saved {state.bytes_written} bytes ({state.chunks} chunks, gaps={state.seq_gaps}) to {out_path}"
            )
    return 0


if __name__ == "__main__":
    sys.exit(main())
