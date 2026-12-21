"""Data loaders reading directly from workspace notes (single source of truth)."""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOTES_DIR = ROOT / "notes"
SCRIPTS_DIR = ROOT / "scripts"
CAPTURES_DIR = ROOT / "captures"


@dataclass(frozen=True)
class CmdIdEntry:
    hex_id: str
    dec_id: int
    sub_id: int
    name: str
    verified_live: bool = False


@dataclass(frozen=True)
class GattEntry:
    service: str
    characteristic: str
    flags: str
    notes: str


@dataclass(frozen=True)
class EndpointEntry:
    group: str
    path: str
    notes: str


@dataclass
class WorkspaceData:
    cmd_ids: list[CmdIdEntry] = field(default_factory=list)
    gatt_rows: list[GattEntry] = field(default_factory=list)
    cloud_endpoints: list[EndpointEntry] = field(default_factory=list)
    watch_faces: list[str] = field(default_factory=list)
    doc_files: list[Path] = field(default_factory=list)
    captures: list[Path] = field(default_factory=list)


LIVE_CMD_IDS = {
    0x0001, 0x0002, 0x0003, 0x0005, 0x000E, 0x000F, 0x0010, 0x0011,
    0x0015, 0x0016, 0x001E, 0x0022, 0x0027, 0x0030, 0x0039, 0x003F,
}


def load_cmd_ids() -> list[CmdIdEntry]:
    path = NOTES_DIR / "cmd_id_table.md"
    if not path.exists():
        return []
    rows: list[CmdIdEntry] = []
    pat = re.compile(r"^\|\s*`(0x[0-9a-fA-F]+)`\s*\|\s*(\d+)\s*\|\s*(\d+)\s*\|\s*`([^`]+)`\s*\|")
    for line in path.read_text(encoding="utf-8").splitlines():
        m = pat.match(line.strip())
        if m:
            dec = int(m.group(2))
            rows.append(
                CmdIdEntry(
                    hex_id=m.group(1),
                    dec_id=dec,
                    sub_id=int(m.group(3)),
                    name=m.group(4),
                    verified_live=dec in LIVE_CMD_IDS,
                )
            )
    return rows


def load_gatt_rows() -> list[GattEntry]:
    path = NOTES_DIR / "watch_endpoints.md"
    if not path.exists():
        return []
    rows: list[GattEntry] = []
    in_table = False
    last_service = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("### Live BLE GATT Services"):
            in_table = True
            continue
        if in_table and line.startswith("### "):
            break
        if in_table and line.startswith("|") and not line.startswith("| Service") and not line.startswith("|---"):
            cols = [c.strip() for c in line.strip("|").split("|")]
            if len(cols) >= 4:
                svc = cols[0].replace("**", "") or last_service
                last_service = svc
                rows.append(
                    GattEntry(
                        service=svc,
                        characteristic=cols[1].replace("**", ""),
                        flags=cols[2],
                        notes=cols[3],
                    )
                )
    return rows


def load_cloud_endpoints() -> list[EndpointEntry]:
    path = NOTES_DIR / "watch_endpoints.md"
    if not path.exists():
        return []
    rows: list[EndpointEntry] = []
    in_cloud = False
    group = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("## 3. Cloud HTTP API"):
            in_cloud = True
            continue
        if in_cloud and line.startswith("## "):
            break
        if in_cloud and line.startswith("### "):
            group = line.replace("### ", "").strip()
            continue
        if in_cloud and line.startswith("- `"):
            m = re.match(r"^- `([^`]+)`(.*)$", line.strip())
            if m:
                extra = m.group(2).strip(" *()")
                rows.append(EndpointEntry(group=group, path=m.group(1), notes=extra))
    return rows


def load_watch_faces() -> list[str]:
    path = NOTES_DIR / "wire_protocol.md"
    if not path.exists():
        return []
    faces: list[str] = []
    in_faces = False
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("## 4. Installed Watch Faces"):
            in_faces = True
            continue
        if in_faces and line.startswith("---"):
            break
        if in_faces and re.match(r"^\s*\d+\.\s+`", line):
            faces.append(line.strip())
    return faces


def load_captures() -> list[Path]:
    if not CAPTURES_DIR.exists():
        return []
    found: list[Path] = []
    for ext in ("*.cfa", "*.log", "*.pcap", "*.pcapng"):
        found.extend(CAPTURES_DIR.rglob(ext))
    return sorted(found, key=lambda p: p.stat().st_mtime if p.exists() else 0, reverse=True)


@dataclass(frozen=True)
class CapturedFrame:
    frame_no: int
    direction: str
    cmd_id: str
    length: int
    crc_valid: bool | None
    unsupported: bool
    decoded_json: str


def load_btsnoop_frames(path: Path | None = None, tx_h: str = "0x0026", rx_h: str = "0x0028") -> list[CapturedFrame]:
    """Reassemble Creek BLE frames from a btsnoop capture using tshark + creek_proto."""
    if path is None:
        caps = [p for p in load_captures() if p.suffix in (".cfa", ".pcap", ".pcapng")]
        if not caps:
            return []
        path = caps[0]
    if str(SCRIPTS_DIR) not in sys.path:
        sys.path.insert(0, str(SCRIPTS_DIR))
    if not shutil.which("tshark"):
        return []
    try:
        from creek_proto import FrameReassembler, pb_pretty

        r = subprocess.run(
            [
                "tshark",
                "-r",
                str(path),
                "-Y",
                f"(btatt.handle == {tx_h} || btatt.handle == {rx_h}) && btatt.value",
                "-T",
                "fields",
                "-e",
                "frame.number",
                "-e",
                "btatt.handle",
                "-e",
                "btatt.value",
            ],
            capture_output=True,
            text=True,
            timeout=20,
        )
        if r.returncode != 0:
            return []
        reasm_tx = FrameReassembler()
        reasm_rx = FrameReassembler()
        out: list[CapturedFrame] = []
        for line in r.stdout.splitlines():
            parts = line.split("\t")
            if len(parts) < 3 or not parts[2]:
                continue
            fno, hdl, val = int(parts[0]), parts[1], bytes.fromhex(parts[2])
            is_tx = hdl == tx_h
            frame = (reasm_tx if is_tx else reasm_rx).feed(val)
            if not frame:
                continue
            decoded = pb_pretty(frame.payload) if frame.payload else {}
            out.append(
                CapturedFrame(
                    frame_no=fno,
                    direction="TX" if is_tx else "RX",
                    cmd_id=f"0x{frame.cmd_id:04x}",
                    length=frame.total_len,
                    crc_valid=frame.crc_valid,
                    unsupported=(len(frame.reserved) >= 3 and frame.reserved[2] == 1),
                    decoded_json=json.dumps(decoded, indent=2, ensure_ascii=False),
                )
            )
        return out
    except Exception:
        return []


def load_workspace() -> WorkspaceData:
    docs = sorted(NOTES_DIR.glob("*.md")) if NOTES_DIR.exists() else []
    return WorkspaceData(
        cmd_ids=load_cmd_ids(),
        gatt_rows=load_gatt_rows(),
        cloud_endpoints=load_cloud_endpoints(),
        watch_faces=load_watch_faces(),
        doc_files=docs,
        captures=load_captures(),
    )
