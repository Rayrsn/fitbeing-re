"""Read-only action runners invoked from the Tools tab."""

from __future__ import annotations

import subprocess
from dataclasses import dataclass
from pathlib import Path

from tui.data import SCRIPTS_DIR, load_captures


@dataclass(frozen=True)
class ToolAction:
    key: str
    title: str
    description: str
    command: list[str] | None = None
    requires_confirm: bool = False


def get_tool_actions(token: str | None = None) -> list[ToolAction]:
    captures = [p for p in load_captures() if p.suffix in (".cfa", ".pcap", ".pcapng")]
    latest_cap = str(captures[0]) if captures else "<no_capture_found>"
    fw_live_cmd = [
        "python3",
        str(SCRIPTS_DIR / "check_firmware_update.py"),
        "--firmware-id",
        "4058",
        "--mac",
        "F4:4E:FD:A2:F2:6F",
    ]
    if token:
        fw_live_cmd.extend(["--token", token])
    return [
        ToolAction(
            key="fw_dry",
            title="Firmware Update Request (Dry-Run)",
            description="Preview the exact POST /service-device/v1/upgrade payload for Btalk 3 GPS (4058).",
            command=[
                "python3",
                str(SCRIPTS_DIR / "check_firmware_update.py"),
                "--dry-run",
                "--firmware-id",
                "4058",
                "--mac",
                "F4:4E:FD:A2:F2:6F",
            ],
        ),
        ToolAction(
            key="fw_live",
            title=(
                "Firmware Update Check (Live, Authenticated)"
                if token
                else "Firmware Update Check (Live, Unauthenticated)"
            ),
            description=(
                "Sends POST /service-device/v1/upgrade using the in-memory session token."
                if token
                else "Pings /service-device/v1/upgrade without auth (press 't' to set a token)."
            ),
            command=fw_live_cmd,
        ),
        ToolAction(
            key="parse_btsnoop",
            title="Parse Latest BTSnoop Capture",
            description=f"Reassemble Creek frames & verify CRC-16 on {Path(latest_cap).name}.",
            command=[
                "python3",
                str(SCRIPTS_DIR / "parse_creek_btsnoop.py"),
                latest_cap,
            ]
            if captures
            else None,
        ),
        ToolAction(
            key="gatt_info",
            title="Read Live Watch GATT Info (BlueZ)",
            description="Connects LE read-only to F4:4E:FD:A2:F2:6F, dumps GATT table, then disconnects.",
            command=["python3", str(SCRIPTS_DIR / "btalk_gatt_info.py")],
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
