"""Charmbracelet / Bubblegum-inspired Rich views with live theme & config support."""

from __future__ import annotations

from rich import box
from rich.console import Group, RenderableType
from rich.layout import Layout
from rich.markdown import Markdown
from rich.panel import Panel
from rich.table import Table
from rich.text import Text

from tui.actions import ToolAction
from tui.config import TuiConfig, Theme
from tui.data import CapturedFrame, WorkspaceData

TABS = [
    ("1", "Overview"),
    ("2", "CmdIds"),
    ("3", "GATT"),
    ("4", "Cloud"),
    ("5", "Auth"),
    ("6", "Tools"),
    ("7", "Docs"),
    ("8", "Settings"),
    ("9", "Frames"),
]

SETTINGS_ITEMS = [
    ("theme", "Color Theme", "Cycle: bubblegum · catppuccin · tokyonight · gruvbox"),
    ("base_url", "Cloud Base URL", "Cycle server node or press Enter for custom URL"),
    ("firmware_id", "Firmware / Device ID", "4058 (BLE hw) · 4564058 (cloud) or custom"),
    ("firmware_version", "Firmware Version", "Optional current version string sent on check"),
    ("watch_mac", "Watch MAC Address", "Used by BlueZ GATT & firmware request"),
    ("language", "Language (Lang-Code)", "Cycle: en · tr · zh · de · fr · es"),
    ("upgrade_method", "HTTP Method", "POST (app default) or GET"),
]


def render_header(
    active_tab: int,
    search_query: str,
    searching: bool,
    has_token: bool,
    config: TuiConfig,
) -> Panel:
    th = config.palette
    title = Text()
    title.append(" ✿ FITBEING ", style=f"bold {th.bg_dark} on {th.accent}")
    title.append("  Btalk 3 GPS  ", style=f"bold {th.fg}")
    title.append(f"leopard · {config.firmware_id} · {th.name}", style=th.muted)

    right = Text()
    if has_token:
        right.append(" ● SIGNED IN ", style=f"bold {th.bg_dark} on {th.success}")
    else:
        right.append(" ○ SIGNED OUT ", style=f"{th.warning}")
    if searching:
        right.append("  ")
        right.append(" / ", style=f"bold {th.bg_dark} on {th.warning}")
        right.append(f" {search_query}_", style=f"bold {th.warning}")
    elif search_query:
        right.append(f"  filter: {search_query}", style=f"bold {th.warning}")

    tabs = Text()
    for idx, (num, label) in enumerate(TABS):
        if idx == active_tab:
            tabs.append(f" {num}:{label} ", style=f"bold {th.bg_dark} on {th.primary}")
        else:
            tabs.append(f" {num}:{label} ", style=th.muted)
        tabs.append(" ")

    grid = Table.grid(expand=True)
    grid.add_column(ratio=1)
    grid.add_column(justify="right")
    grid.add_row(title, right)
    grid.add_row(tabs, Text(""))

    return Panel(grid, border_style=th.accent, box=box.ROUNDED, padding=(0, 1))


def render_footer(active_tab: int, status: str, status_ok: bool, th: Theme) -> Panel:
    if active_tab == 7:
        binds = [
            ("↑/↓", "Select"),
            ("←/→", "Cycle"),
            ("Enter", "Edit"),
            ("c", "Theme"),
            ("t", "Sign in"),
            ("q", "Quit"),
        ]
    elif active_tab == 5:
        binds = [
            ("1-9 / Tab", "Tabs"),
            ("↑/↓", "Scroll"),
            ("o", "Focus Output"),
            ("Enter", "Run"),
            ("y/n", "Confirm"),
            ("c", "Theme"),
            ("q", "Quit"),
        ]
    else:
        binds = [
            ("1-9 / Tab", "Tabs"),
            ("↑/↓ / j/k", "Scroll"),
            ("/", "Search"),
            ("c", "Theme"),
            ("t", "Sign in"),
            ("Enter", "Run"),
            ("r", "Reload"),
            ("q", "Quit"),
        ]

    keys = Text()
    for i, (k, desc) in enumerate(binds):
        if i:
            keys.append("  ")
        keys.append(f" {k} ", style=f"bold {th.primary}")
        keys.append(desc, style=th.muted)

    msg = Text(status, style=f"bold {th.success if status_ok else th.danger}") if status else Text("")
    grid = Table.grid(expand=True)
    grid.add_column(ratio=1)
    grid.add_column(justify="right")
    grid.add_row(keys, msg)
    return Panel(grid, border_style=th.secondary, box=box.ROUNDED, padding=(0, 1))


def render_overview(data: WorkspaceData, config: TuiConfig) -> RenderableType:
    th = config.palette
    watch = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    watch.add_column("Field", style=th.muted, width=20)
    watch.add_column("Value", style=f"bold {th.fg}")
    watch.add_row("Watch Name", "Btalk 3 GPS")
    watch.add_row("MAC Address", f"{config.watch_mac} (public, dual-mode)")
    watch.add_row("Model / Codename", "leopard  (Actions 10D6:B009)")
    watch.add_row("Active Firmware ID", f"{config.firmware_id}  (BLE: 4058 · Cloud: 4564058)")
    watch.add_row("Cloud Region", config.base_url)
    watch.add_row("Display", "466 × 466  (radius 233)")
    watch.add_row("GNSS Module", "UC6228CI  (.agnss offline ephemeris)")
    watch.add_row("BLE Service", "00000ff0 → TX 00000001 / RX 00000002")
    watch.add_row("Framing / CRC", "0xC1/C2/C3  ·  CRC-16/CCITT-FALSE (LE)")

    stats = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    stats.add_column("Metric", style=th.muted, width=22)
    stats.add_column("Count", style=f"bold {th.success}", justify="right")
    live_count = len({c.dec_id for c in data.cmd_ids if c.verified_live})
    stats.add_row("Mapped CmdIds", f"{len(data.cmd_ids)} / 143")
    stats.add_row("Live-Verified Base IDs", str(live_count))
    stats.add_row("GATT Attributes", str(len(data.gatt_rows)))
    stats.add_row("Cloud Endpoints", str(len(data.cloud_endpoints)))
    stats.add_row("Installed Watch Faces", str(len(data.watch_faces)))
    stats.add_row("Research Notes", str(len(data.doc_files)))
    stats.add_row("Local Captures", str(len(data.captures)))

    faces_text = Text()
    for f in data.watch_faces:
        clean = f.replace("`", "").replace("**", "")
        if "active" in clean.lower():
            faces_text.append(f"● {clean}\n", style=f"bold {th.success}")
        else:
            faces_text.append(f"○ {clean}\n", style=th.fg)
    if not data.watch_faces:
        faces_text.append("(no watch face inventory found)", style=th.muted)

    top = Layout()
    top.split_row(
        Layout(Panel(watch, title=f"[bold {th.primary}]✿ Watch Identity[/]", border_style=th.primary, box=box.ROUNDED), ratio=3),
        Layout(Panel(stats, title=f"[bold {th.secondary}]◆ Workspace Index[/]", border_style=th.secondary, box=box.ROUNDED), ratio=2),
    )

    bottom = Panel(
        faces_text,
        title=f"[bold {th.warning}]Installed Watch Faces (cmd 0x0016 · ~3.0 MB total / ~1.4 MB free)[/]",
        border_style=th.warning,
        box=box.ROUNDED,
        padding=(0, 1),
    )

    layout = Layout()
    layout.split_column(Layout(top, size=13), Layout(bottom, ratio=1))
    return layout


def render_cmd_ids(
    data: WorkspaceData,
    query: str,
    selected: int,
    scroll: int,
    visible_rows: int,
    th: Theme,
) -> tuple[RenderableType, int, int]:
    q = query.strip().lower()
    items = [
        c for c in data.cmd_ids
        if not q or q in c.hex_id.lower() or q in c.name.lower() or q == str(c.dec_id)
    ]
    total = len(items)
    selected = max(0, min(selected, max(0, total - 1)))
    if selected < scroll:
        scroll = selected
    elif selected >= scroll + visible_rows:
        scroll = selected - visible_rows + 1
    scroll = max(0, scroll)

    table = Table(box=box.SIMPLE_HEAD, expand=True, padding=(0, 1))
    table.add_column("Hex", style=th.primary, width=8)
    table.add_column("Dec", style=th.muted, width=5, justify="right")
    table.add_column("Sub", style=th.muted, width=4, justify="right")
    table.add_column("Enum Name", style=th.fg, ratio=1)
    table.add_column("Status", width=12, justify="center")

    for offset, entry in enumerate(items[scroll : scroll + visible_rows]):
        idx = scroll + offset
        is_sel = idx == selected
        row_style = f"bold {th.bg_dark} on {th.accent}" if is_sel else ""
        badge = Text("● LIVE", style=f"bold {th.bg_dark}" if is_sel else th.success) if entry.verified_live else Text("static", style=f"{th.bg_dark}" if is_sel else th.muted)
        table.add_row(entry.hex_id, str(entry.dec_id), str(entry.sub_id), entry.name, badge, style=row_style)

    panel = Panel(
        table,
        title=f"[bold {th.primary}]Creek Wearable CmdId Table[/] [dim]({total} matching · {scroll + 1 if total else 0}-{min(scroll + visible_rows, total)})[/]",
        border_style=th.accent,
        box=box.ROUNDED,
    )
    return panel, selected, scroll


def render_gatt(data: WorkspaceData, query: str, config: TuiConfig) -> RenderableType:
    th = config.palette
    q = query.strip().lower()
    table = Table(box=box.SIMPLE_HEAD, expand=True, padding=(0, 1))
    table.add_column("Service", style=th.primary, width=32)
    table.add_column("Characteristic", style=th.secondary, width=30)
    table.add_column("Flags", style=th.warning, width=28)
    table.add_column("Notes", style=th.fg, ratio=1)

    for row in data.gatt_rows:
        blob = f"{row.service} {row.characteristic} {row.flags} {row.notes}".lower()
        if q and q not in blob:
            continue
        is_primary = "0ff0" in row.service.lower()
        svc_style = f"bold {th.success}" if is_primary else th.primary
        table.add_row(Text(row.service, style=svc_style), row.characteristic, row.flags, row.notes)

    bredr = Text()
    bredr.append("00001101 ", style=f"bold {th.success}")
    bredr.append("SPP   ")
    bredr.append("0000110c/e ", style=th.primary)
    bredr.append("AVRCP   ")
    bredr.append("0000111e ", style=th.primary)
    bredr.append("Handsfree   ")
    bredr.append("00001124 ", style=th.primary)
    bredr.append("HID   ")
    bredr.append("00001132 ", style=th.primary)
    bredr.append("MAP   ")
    bredr.append("00001200 ", style=th.primary)
    bredr.append("PnP")

    layout = Layout()
    layout.split_column(
        Layout(Panel(table, title=f"[bold {th.primary}]Live BLE GATT Table ({config.watch_mac})[/]", border_style=th.accent, box=box.ROUNDED), ratio=1),
        Layout(Panel(bredr, title=f"[bold {th.secondary}]Classic BT (BR/EDR) Profiles[/]", border_style=th.secondary, box=box.ROUNDED), size=3),
    )
    return layout


def render_cloud(
    data: WorkspaceData,
    query: str,
    selected: int,
    scroll: int,
    visible_rows: int,
    th: Theme,
) -> tuple[RenderableType, int, int]:
    q = query.strip().lower()
    items = [
        e for e in data.cloud_endpoints
        if not q or q in e.group.lower() or q in e.path.lower() or q in e.notes.lower()
    ]
    total = len(items)
    selected = max(0, min(selected, max(0, total - 1)))
    if selected < scroll:
        scroll = selected
    elif selected >= scroll + visible_rows:
        scroll = selected - visible_rows + 1
    scroll = max(0, scroll)

    table = Table(box=box.SIMPLE_HEAD, expand=True, padding=(0, 1))
    table.add_column("Group", style=th.secondary, width=28)
    table.add_column("Path", style=th.primary, ratio=1)
    table.add_column("Notes", style=th.muted, ratio=1)

    for offset, entry in enumerate(items[scroll : scroll + visible_rows]):
        idx = scroll + offset
        row_style = f"bold {th.bg_dark} on {th.accent}" if idx == selected else ""
        table.add_row(entry.group[:26], entry.path, entry.notes, style=row_style)

    panel = Panel(
        table,
        title=f"[bold {th.primary}]Cloud HTTP API Endpoints[/] [dim]({total} matching · {scroll + 1 if total else 0}-{min(scroll + visible_rows, total)})[/]",
        border_style=th.accent,
        box=box.ROUNDED,
    )
    return panel, selected, scroll


def render_auth_flow(has_token: bool, config: TuiConfig) -> RenderableType:
    th = config.palette
    flow = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    flow.add_column("Step", style=th.primary, width=10)
    flow.add_column("Detail", style=th.fg, ratio=1)
    flow.add_row("1. Login", f"POST {config.base_url}/service-user/v2/authManager/login")
    flow.add_row("2. Headers", f"Lang-Code: {config.language}   ·   Content-Type: application/json")
    flow.add_row("3. Body", "account, authTypeEnum (\"2\"=email), customerCode, key, mobileId, password")
    flow.add_row("4. Key", "Global.encryptAppKey() → bcrypt (DBCrypt)")
    flow.add_row("5. Pass", "base64(RSA_PKCS1v15(md5(pw)[:18] + sha256(sha256(pw))[-18:]))")
    flow.add_row("6. Token", "Response data.tokenInfo → stored in memory as Authorization")
    flow.add_row("7. Upgrade", f"{config.upgrade_method} {config.base_url}/service-device/v1/upgrade")

    state = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    state.add_column("Key", style=th.muted, width=16)
    state.add_column("Value", style=th.fg)
    state.add_row(
        "Session",
        Text("● Signed in (memory only)" if has_token else "○ Signed out (press 't')", style=th.success if has_token else th.warning),
    )
    state.add_row("Region", config.base_url)
    state.add_row("Firmware ID", config.firmware_id)
    state.add_row("Persistence", "Memory only (never saved)")
    state.add_row("Sign Out", "Press 't' + empty email")

    schema = Text()
    schema.append(f"{config.upgrade_method} {config.base_url}/service-device/v1/upgrade\n", style=f"bold {th.primary}")
    schema.append("{\n", style=th.muted)
    fields = [
        ("appName", '"Fitbeing"'),
        ("appVersion", '"2.8.15"'),
        ("firmwareId", config.firmware_id),
        ("firmwareVersion", f'"{config.firmware_version}"'),
        ("macId", f'"{config.watch_mac}"'),
        ("phoneModel", '"Android"'),
        ("phoneSystem", '"Android"'),
        ("recoverFlag", "0"),
        ("popupNum", "0"),
    ]
    for k, v in fields:
        schema.append(f'  "{k}"', style=th.secondary)
        schema.append(": ", style=th.muted)
        schema.append(f"{v}\n", style=th.success)
    schema.append("}", style=th.muted)

    top = Layout()
    top.split_row(
        Layout(Panel(flow, title=f"[bold {th.primary}]✿ Auth & Upgrade Flow[/]", border_style=th.accent, box=box.ROUNDED), ratio=3),
        Layout(Panel(state, title=f"[bold {th.secondary}]Session State[/]", border_style=th.secondary, box=box.ROUNDED), ratio=2),
    )
    layout = Layout()
    layout.split_column(
        Layout(top, size=12),
        Layout(Panel(schema, title=f"[bold {th.warning}]Live Upgrade Payload Preview[/]", border_style=th.warning, box=box.ROUNDED, padding=(0, 1)), ratio=1),
    )
    return layout


def render_tools(
    actions: list[ToolAction],
    selected: int,
    output_title: str,
    output_body: str,
    output_ok: bool,
    output_scroll: int,
    focus_output: bool,
    confirm_action: ToolAction | None,
    th: Theme,
) -> tuple[RenderableType, int]:
    menu = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    menu.add_column("Item", ratio=1)
    for idx, act in enumerate(actions):
        is_sel = idx == selected
        t = Text()
        badge = " [BLE]" if act.requires_confirm else ""
        if is_sel:
            t.append("▸ ", style=f"bold {th.bg_dark}")
            t.append(act.title + badge, style=f"bold {th.bg_dark}")
            row_style = f"on {th.primary}"
        else:
            t.append("  ", style=th.muted)
            t.append(act.title, style=f"bold {th.fg}")
            if badge:
                t.append(badge, style=th.warning)
            row_style = ""
        t.append(f"\n   {act.description}", style=th.bg_dark if is_sel else th.muted)
        menu.add_row(t, style=row_style)

    if confirm_action is not None:
        msg = Text()
        msg.append("Confirm BLE / live device action?\n\n", style=f"bold {th.warning}")
        msg.append(f"  {confirm_action.title}\n", style=f"bold {th.fg}")
        msg.append(f"  {confirm_action.description}\n\n", style=th.muted)
        msg.append("  Press ", style=th.muted)
        msg.append(" y ", style=f"bold {th.bg_dark} on {th.success}")
        msg.append(" to run  ·  ", style=th.muted)
        msg.append(" n ", style=f"bold {th.bg_dark} on {th.danger}")
        msg.append(" to cancel", style=th.muted)
        out_panel = Panel(
            msg,
            title=f"[bold {th.warning}]⚠ Confirmation Required[/]",
            border_style=th.warning,
            box=box.ROUNDED,
            padding=(1, 1),
        )
    else:
        lines = (output_body or "Press Enter to run the selected tool.").splitlines()
        max_scroll = max(0, len(lines) - 10)
        output_scroll = max(0, min(output_scroll, max_scroll))
        visible = "\n".join(lines[output_scroll : output_scroll + 80])
        out_color = th.success if output_ok else th.danger
        scroll_hint = f" [dim](line {output_scroll + 1}/{len(lines)})[/]" if len(lines) > 15 else ""
        focus_mark = " ◆" if focus_output else ""
        out_panel = Panel(
            Text(visible, style=th.fg if output_body else th.muted),
            title=f"[bold {out_color}]{output_title or 'Output'}{focus_mark}[/]{scroll_hint}",
            border_style=th.primary if focus_output else (out_color if output_body else th.muted),
            box=box.ROUNDED,
            padding=(0, 1),
        )

    layout = Layout()
    layout.split_row(
        Layout(Panel(menu, title=f"[bold {th.primary}]Tools (Enter Run · o Output)[/]", border_style=th.muted if focus_output else th.accent, box=box.ROUNDED), ratio=2),
        Layout(out_panel, ratio=3),
    )
    return layout, output_scroll


def render_docs(
    data: WorkspaceData,
    selected: int,
    doc_scroll: int,
    th: Theme,
) -> tuple[RenderableType, int, int]:
    docs = data.doc_files
    selected = max(0, min(selected, max(0, len(docs) - 1)))

    menu = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    menu.add_column("File", ratio=1)
    for idx, p in enumerate(docs):
        style = f"bold {th.bg_dark} on {th.primary}" if idx == selected else th.fg
        prefix = "▸ " if idx == selected else "  "
        menu.add_row(f"{prefix}{p.name}", style=style)

    preview: RenderableType = Text("No docs found.", style=th.muted)
    title = "Document Preview"
    if docs:
        chosen = docs[selected]
        title = chosen.name
        lines = chosen.read_text(encoding="utf-8", errors="replace").splitlines()
        doc_scroll = max(0, min(doc_scroll, max(0, len(lines) - 10)))
        snippet = "\n".join(lines[doc_scroll : doc_scroll + 60])
        preview = Group(Markdown(snippet))

    layout = Layout()
    layout.split_row(
        Layout(Panel(menu, title=f"[bold {th.secondary}]notes/[/]", border_style=th.secondary, box=box.ROUNDED), size=34),
        Layout(Panel(preview, title=f"[bold {th.primary}]{title}[/] [dim](line {doc_scroll + 1})[/]", border_style=th.accent, box=box.ROUNDED, padding=(0, 1)), ratio=1),
    )
    return layout, selected, doc_scroll


def render_settings(config: TuiConfig, selected: int) -> RenderableType:
    th = config.palette
    table = Table(box=box.SIMPLE_HEAD, expand=True, padding=(0, 1))
    table.add_column("Setting", width=24)
    table.add_column("Value", width=40)
    table.add_column("Description", ratio=1)

    for idx, (field_name, label, desc) in enumerate(SETTINGS_ITEMS):
        is_sel = idx == selected
        val = str(getattr(config, field_name)) or "(empty)"
        row_style = f"bold {th.bg_dark} on {th.accent}" if is_sel else ""
        prefix = "▸ " if is_sel else "  "
        table.add_row(
            f"{prefix}{label}",
            val,
            desc,
            style=row_style,
        )

    hint = Text()
    hint.append("Saved automatically to ", style=th.muted)
    hint.append("tui/settings.json", style=f"bold {th.primary}")
    hint.append(" (gitignored).  Use ", style=th.muted)
    hint.append("←/→", style=f"bold {th.warning}")
    hint.append(" to cycle preset values or ", style=th.muted)
    hint.append("Enter", style=f"bold {th.warning}")
    hint.append(" to type a custom value.", style=th.muted)

    layout = Layout()
    layout.split_column(
        Layout(Panel(table, title=f"[bold {th.primary}]✿ Settings & Color Theme[/]", border_style=th.accent, box=box.ROUNDED), ratio=1),
        Layout(Panel(hint, border_style=th.secondary, box=box.ROUNDED, padding=(0, 1)), size=3),
    )
    return layout


def render_frames(
    frames: list[CapturedFrame],
    query: str,
    selected: int,
    scroll: int,
    visible_rows: int,
    th: Theme,
) -> tuple[RenderableType, int, int]:
    q = query.strip().lower()
    items = [
        f
        for f in frames
        if not q
        or q in f.cmd_id.lower()
        or q in f.direction.lower()
        or q in f.decoded_json.lower()
    ]
    total = len(items)
    selected = max(0, min(selected, max(0, total - 1)))
    if selected < scroll:
        scroll = selected
    elif selected >= scroll + visible_rows:
        scroll = selected - visible_rows + 1
    scroll = max(0, scroll)

    table = Table(box=box.SIMPLE_HEAD, expand=True, padding=(0, 1))
    table.add_column("#", style=th.muted, width=5, justify="right")
    table.add_column("Dir", width=4, justify="center")
    table.add_column("Cmd", style=th.primary, width=8)
    table.add_column("Len", style=th.muted, width=5, justify="right")
    table.add_column("CRC", width=4, justify="center")

    for offset, f in enumerate(items[scroll : scroll + visible_rows]):
        idx = scroll + offset
        is_sel = idx == selected
        row_style = f"bold {th.bg_dark} on {th.accent}" if is_sel else ""
        crc_txt = "✓" if f.crc_valid is True else ("✗" if f.crc_valid is False else "·")
        table.add_row(str(f.frame_no), f.direction, f.cmd_id, str(f.length), crc_txt, style=row_style)

    detail = "No btsnoop frames loaded (check captures/ and tshark)."
    title = "Decoded Protobuf Payload"
    if items:
        chosen = items[selected]
        flag = "  [unsupported]" if chosen.unsupported else ""
        title = f"Frame #{chosen.frame_no}  {chosen.direction}  {chosen.cmd_id}{flag}"
        detail = chosen.decoded_json

    layout = Layout()
    layout.split_row(
        Layout(
            Panel(
                table,
                title=f"[bold {th.primary}]BTSnoop Frames[/] [dim]({total} matching)[/]",
                border_style=th.accent,
                box=box.ROUNDED,
            ),
            size=38,
        ),
        Layout(
            Panel(
                Text(detail, style=th.fg if items else th.muted),
                title=f"[bold {th.secondary}]{title}[/]",
                border_style=th.secondary,
                box=box.ROUNDED,
                padding=(0, 1),
            ),
            ratio=1,
        ),
    )
    return layout, selected, scroll
