"""Data loaders reading directly from workspace notes (single source of truth)."""

from __future__ import annotations

import re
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
