"""Read-only action runners invoked from the Tools tab."""

from __future__ import annotations

import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

from tui.config import TuiConfig
from tui.data import SCRIPTS_DIR, load_captures


@dataclass(frozen=True)
class ToolAction:
    key: str
    title: str
    description: str
    command: list[str] | None = None
    requires_confirm: bool = False


def get_tool_actions(token: str | None = None, config: TuiConfig | None = None) -> list[ToolAction]:
    cfg = config or TuiConfig()
    captures = [p for p in load_captures() if p.suffix in (".cfa", ".pcap", ".pcapng")]
    latest_cap = str(captures[0]) if captures else "<no_capture_found>"
    fw_base = [
        sys.executable,
        str(SCRIPTS_DIR / "check_firmware_update.py"),
        "--base-url",
        cfg.base_url,
        "--method",
        cfg.upgrade_method,
        "--firmware-id",
        cfg.firmware_id,
        "--mac",
        cfg.watch_mac,
        "--language",
        cfg.language,
    ]
    if cfg.firmware_version:
        fw_base.extend(["--version", cfg.firmware_version])

    fw_dry_cmd = [*fw_base, "--dry-run"]
    fw_live_cmd = [*fw_base, *(["--token", token] if token else [])]
    def _cq(action: str, extra: list[str] | None = None) -> list[str]:
        cmd = [
            sys.executable,
            str(SCRIPTS_DIR / "cloud_query.py"),
            action,
            "--base-url",
            cfg.base_url,
            "--firmware-id",
            cfg.firmware_id,
            "--language",
            cfg.language,
        ]
        if extra:
            cmd.extend(extra)
        if token:
            cmd.extend(["--token", token])
        return cmd

    return [
        ToolAction(
            key="fw_dry",
            title="Firmware Update Request (Dry-Run)",
            description=f"Preview {cfg.upgrade_method} {cfg.base_url}/service-device/v1/upgrade (id={cfg.firmware_id}).",
            command=fw_dry_cmd,
        ),
        ToolAction(
            key="fw_live",
            title=(
                "Firmware Update Check (Live, Authenticated)"
                if token
                else "Firmware Update Check (Live, Unauthenticated)"
            ),
            description=(
                f"Sends {cfg.upgrade_method} using in-memory session token to {cfg.base_url}."
                if token
                else f"Pings {cfg.base_url} without auth (press 't' to sign in)."
            ),
            command=fw_live_cmd,
        ),
        ToolAction(
            key="dial_list",
            title="Watch Face Catalog (listFirmware)",
            description=f"List downloadable watch faces for firmwareId={cfg.firmware_id}.",
            command=_cq("dial-list"),
        ),
        ToolAction(
            key="ephemeris",
            title="AGNSS Ephemeris URL (UC6228CI)",
            description="Fetch signed S3 URL for latest UC6228CI .agnss offline ephemeris.",
            command=_cq("ephemeris", ["--ephemeris-type", "UC6228CI"]),
        ),
        ToolAction(
            key="manual",
            title="Check Product Manual Exists",
            description=f"POST /service-device/v1/device/isExistInstructions for {cfg.firmware_id}.",
            command=_cq("manual"),
        ),
        ToolAction(
            key="user_info",
            title="User Profile Keys (GET /user/info)",
            description="Verify session token and list returned profile field names.",
            command=_cq("user-info"),
        ),
        ToolAction(
            key="timezones",
            title="Timezone Catalog (timezone/pages)",
            description="Fetch first page of supported watch timezone entries.",
            command=_cq("timezones"),
        ),
        ToolAction(
            key="ephemeris_realtime",
            title="AGNSS Realtime Ephemeris (UC6228CI)",
            description="GET /service-device/v2/ephemeris/realTime?ephemerisType=UC6228CI.",
            command=_cq("ephemeris-realtime", ["--ephemeris-type", "UC6228CI"]),
        ),
        ToolAction(
            key="dial_classify",
            title="Watch Face Categories (classify/pb/list)",
            description="POST /service-parts/v1/dial/classify/pb/list for current firmwareId.",
            command=_cq("dial-classify"),
        ),
        ToolAction(
            key="health_goal",
            title="Cloud Health Goals (GET /goal)",
            description="Fetch configured activity / sleep goals from cloud.",
            command=_cq("health-goal"),
        ),
        ToolAction(
            key="health_sport",
            title="Cloud Workouts (sport/getSportPage)",
            description="Fetch first page of synced workout records.",
            command=_cq("health-sport"),
        ),
        ToolAction(
            key="weather_search",
            title="Weather Location Search",
            description="GET /service-device/v1/weather/location/search?keyword=London.",
            command=_cq("weather-search", ["--keyword", "London"]),
        ),
        ToolAction(
            key="parse_btsnoop",
            title="Parse Latest BTSnoop Capture",
            description=f"Reassemble Creek frames & verify CRC-16 on {Path(latest_cap).name}.",
            command=[
                sys.executable,
                str(SCRIPTS_DIR / "parse_creek_btsnoop.py"),
                latest_cap,
            ]
            if captures
            else None,
        ),
        ToolAction(
            key="ble_device_info",
            title="BLE: Read Device Info (0x0001)",
            description=f"Direct BLE query on {cfg.watch_mac}: ID, MAC, GNSS, screen size.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "device-info", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_dials",
            title="BLE: List Watch Faces (0x0016)",
            description=f"Direct BLE query on {cfg.watch_mac}: installed dials & free storage.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "dials", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_screen",
            title="BLE: Read Screen Settings (0x0009)",
            description="Inquire brightness, duration, night adjust, raise-to-wake, AOD.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "screen", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_health_sizes",
            title="BLE: Pending Health Sync Counts (0x000e)",
            description="Query stored health record counts waiting on the watch.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "health-sizes", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_health_realtime",
            title="BLE: Live Health Snapshot (0x0044)",
            description="Read live steps, calories, distance, SpO2, HRV, stress.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "health-realtime", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_health_sync_dry",
            title="BLE Dry-Run: Health Sync Head (0x010e)",
            description="Preview START_SYNC request frame for activity records.",
            command=[
                sys.executable,
                str(SCRIPTS_DIR / "creek_ble.py"),
                "health-sync",
                "--sync-type",
                "activity",
                "--dry-run",
            ],
        ),
        ToolAction(
            key="ble_table",
            title="BLE: Read Function Table (0x001e)",
            description="Read supported capability entries reported by the watch.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "table", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_sync_time",
            title="BLE: Sync Watch Time (0x0002)",
            description="Send current local date, time, and timezone offset to the watch.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "sync-time", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_find_watch",
            title="BLE: Find My Watch (0x0018)",
            description="Send a find/vibrate request to the watch.",
            command=[sys.executable, str(SCRIPTS_DIR / "creek_ble.py"), "find-watch", "--mac", cfg.watch_mac],
            requires_confirm=True,
        ),
        ToolAction(
            key="ble_set_screen_dry",
            title="BLE Dry-Run: Set Screen (0x0009)",
            description="Preview encoded screen setter frame (brightness=60, interval=10s, raise-wrist=on).",
            command=[
                sys.executable,
                str(SCRIPTS_DIR / "creek_ble.py"),
                "set-screen",
                "--level",
                "60",
                "--interval",
                "10",
                "--raise-wrist",
                "on",
                "--dry-run",
            ],
        ),
        ToolAction(
            key="ble_set_alarm_dry",
            title="BLE Dry-Run: Set Alarm (0x0007)",
            description="Preview encoded alarm setter frame (07:30 Mon-Fri).",
            command=[
                sys.executable,
                str(SCRIPTS_DIR / "creek_ble.py"),
                "set-alarm",
                "--id",
                "1",
                "--hour",
                "7",
                "--minute",
                "30",
                "--repeat",
                "1111100",
                "--dry-run",
            ],
        ),
        ToolAction(
            key="ble_set_disturb_dry",
            title="BLE Dry-Run: Set DND (0x0008)",
            description="Preview encoded Do Not Disturb frame (23:00-07:00).",
            command=[
                sys.executable,
                str(SCRIPTS_DIR / "creek_ble.py"),
                "set-disturb",
                "--start",
                "23:00",
                "--end",
                "07:00",
                "--dry-run",
            ],
        ),
        ToolAction(
            key="ble_push_weather_dry",
            title="BLE Dry-Run: Push Weather (0x0012)",
            description="Preview encoded weather push frame (22C sunny).",
            command=[
                sys.executable,
                str(SCRIPTS_DIR / "creek_ble.py"),
                "push-weather",
                "--temp",
                "22",
                "--max-temp",
                "26",
                "--min-temp",
                "16",
                "--city",
                "Local",
                "--dry-run",
            ],
        ),
        ToolAction(
            key="ble_push_notify_dry",
            title="BLE Dry-Run: Push Notification (0x0113)",
            description="Preview encoded test notification push frame.",
            command=[
                sys.executable,
                str(SCRIPTS_DIR / "creek_ble.py"),
                "push-notify",
                "--title",
                "FitBeing Test",
                "--content",
                "Hello Btalk 3 GPS",
                "--dry-run",
            ],
        ),
        ToolAction(
            key="gatt_info",
            title="Read Live Watch GATT Info (BlueZ)",
            description=f"Connects LE read-only to {cfg.watch_mac}, dumps GATT table, then disconnects.",
            command=[sys.executable, str(SCRIPTS_DIR / "btalk_gatt_info.py"), cfg.watch_mac],
            requires_confirm=True,
        ),
    ]


def run_action(action: ToolAction, timeout: int = 30) -> tuple[bool, str]:
    if not action.command:
        return False, "No capture file found in captures/ yet."
    try:
        proc = subprocess.run(
            action.command,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        output = (proc.stdout or "") + (("\n" + proc.stderr) if proc.stderr else "")
        return proc.returncode == 0, output.strip() or "(no output)"
    except subprocess.TimeoutExpired:
        return False, f"Command timed out after {timeout}s."
    except Exception as exc:
        return False, f"Error running command: {exc}"
