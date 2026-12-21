"""Rich view renderers for every tab of the FitBeing / Btalk 3 GPS TUI."""

from __future__ import annotations

from rich import box
from rich.console import Group, RenderableType
from rich.layout import Layout
from rich.markdown import Markdown
from rich.panel import Panel
from rich.table import Table
from rich.text import Text

from tui.actions import ToolAction
from tui.data import WorkspaceData

# Tokyo Night-inspired palette
ACCENT = "#7aa2f7"
CYAN = "#7dcfff"
GREEN = "#9ece6a"
YELLOW = "#e0af68"
MAGENTA = "#bb9af7"
RED = "#f7768e"
MUTED = "#565f89"
FG = "#c0caf5"

TABS = [
    ("1", "Overview"),
    ("2", "CmdIds"),
    ("3", "GATT / BT"),
    ("4", "Cloud API"),
    ("5", "Auth Flow"),
    ("6", "Tools"),
    ("7", "Docs"),
]


def render_header(active_tab: int, search_query: str, searching: bool, has_token: bool = False) -> Panel:
    title = Text()
    title.append(" ◆ FITBEING ", style=f"bold #1a1b26 on {ACCENT}")
    title.append("  Btalk 3 GPS Explorer  ", style=f"bold {FG}")
    title.append("leopard · 4058 · UC6228CI", style=MUTED)

    tabs = Text()
    for idx, (num, label) in enumerate(TABS):
        if idx == active_tab:
            tabs.append(f" [{num}] {label} ", style=f"bold #1a1b26 on {CYAN}")
        else:
            tabs.append(f" [{num}] {label} ", style=MUTED)
        tabs.append(" ")

    right = Text()
    if has_token:
        right.append(" ● signed in ", style=f"bold {GREEN}")
    else:
        right.append(" ○ signed out ", style=MUTED)
    if searching:
        right.append("  / ", style=f"bold #1a1b26 on {YELLOW}")
        right.append(f" {search_query}_", style=f"bold {YELLOW}")
    elif search_query:
        right.append("  filter: ", style=MUTED)
        right.append(search_query, style=f"bold {YELLOW}")

    grid = Table.grid(expand=True)
    grid.add_column(ratio=1)
    grid.add_column(justify="right")
    grid.add_row(title, right)
    grid.add_row(tabs, Text(""))

    return Panel(grid, border_style=ACCENT, box=box.ROUNDED, padding=(0, 1))


def render_footer(status: str, status_ok: bool = True) -> Panel:
    keys = Text()
    binds = [
        ("1-7 / Tab", "Switch tab"),
        ("↑/↓ / j/k", "Scroll"),
        ("/", "Search"),
        ("t", "Sign in"),
        ("Enter", "Run / Open"),
        ("r", "Reload"),
        ("q", "Quit"),
    ]
    for i, (k, desc) in enumerate(binds):
        if i:
            keys.append("   ")
        keys.append(k, style=f"bold {CYAN}")
        keys.append(f" {desc}", style=MUTED)

    msg = Text(status, style=GREEN if status_ok else RED) if status else Text("")
    grid = Table.grid(expand=True)
    grid.add_column(ratio=1)
    grid.add_column(justify="right")
    grid.add_row(keys, msg)
    return Panel(grid, border_style=MUTED, box=box.ROUNDED, padding=(0, 1))


def render_overview(data: WorkspaceData) -> RenderableType:
    # Watch identity card
    watch = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    watch.add_column("Field", style=MUTED, width=20)
    watch.add_column("Value", style=f"bold {FG}")
    watch.add_row("Watch Name", "Btalk 3 GPS")
    watch.add_row("MAC Address", "F4:4E:FD:A2:F2:6F (public, dual-mode)")
    watch.add_row("Model / Codename", "leopard  (Actions 10D6:B009)")
    watch.add_row("IDs", "BLE: 4058 (0x0fda)  ·  Cloud: 4564058")
    watch.add_row("Display", "466 × 466  (radius 233)")
    watch.add_row("GNSS Module", "UC6228CI  (.agnss offline ephemeris)")
    watch.add_row("BLE Service (Creek)", "00000ff0 → TX 00000001 / RX 00000002")
    watch.add_row("Framing / CRC", "0xC1/C2/C3  ·  CRC-16/CCITT-FALSE (LE)")
    watch.add_row("Negotiated MTU", "244 bytes payload (cmd 0x0022)")

    # Workspace stats card
    stats = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    stats.add_column("Metric", style=MUTED, width=22)
    stats.add_column("Count", style=f"bold {GREEN}", justify="right")
    live_count = len({c.dec_id for c in data.cmd_ids if c.verified_live})
    stats.add_row("Mapped CmdIds", f"{len(data.cmd_ids)} / 143")
    stats.add_row("Live-Verified Base IDs", str(live_count))
    stats.add_row("GATT Attributes", str(len(data.gatt_rows)))
    stats.add_row("Cloud Endpoints", str(len(data.cloud_endpoints)))
    stats.add_row("Installed Watch Faces", str(len(data.watch_faces)))
    stats.add_row("Research Notes", str(len(data.doc_files)))
    stats.add_row("Local Captures", str(len(data.captures)))

    # Installed watch faces card
    faces_text = Text()
    for f in data.watch_faces:
        clean = f.replace("`", "").replace("**", "")
        if "active" in clean.lower():
            faces_text.append(f"● {clean}\n", style=f"bold {GREEN}")
        else:
            faces_text.append(f"○ {clean}\n", style=FG)
    if not data.watch_faces:
        faces_text.append("(no watch face inventory found)", style=MUTED)

    top = Layout(name="top")
    top.split_row(
        Layout(Panel(watch, title=f"[bold {CYAN}]Watch Identity[/]", border_style=CYAN, box=box.ROUNDED), ratio=3),
        Layout(Panel(stats, title=f"[bold {MAGENTA}]Workspace Index[/]", border_style=MAGENTA, box=box.ROUNDED), ratio=2),
    )

    bottom = Panel(
        faces_text,
        title=f"[bold {YELLOW}]Installed Watch Faces (cmd 0x0016 · ~3.0 MB total / ~1.4 MB free)[/]",
        border_style=YELLOW,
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
    table.add_column("Hex", style=CYAN, width=8)
    table.add_column("Dec", style=MUTED, width=5, justify="right")
    table.add_column("Sub", style=MUTED, width=4, justify="right")
    table.add_column("Enum Name", style=FG, ratio=1)
    table.add_column("Status", width=12, justify="center")

    window = items[scroll : scroll + visible_rows]
    for offset, entry in enumerate(window):
        idx = scroll + offset
        row_style = f"bold #1a1b26 on {ACCENT}" if idx == selected else ""
        badge = Text("● LIVE", style=GREEN) if entry.verified_live else Text("static", style=MUTED)
        if idx == selected:
            badge = Text("● LIVE" if entry.verified_live else "static", style="bold #1a1b26")
        table.add_row(entry.hex_id, str(entry.dec_id), str(entry.sub_id), entry.name, badge, style=row_style)

    panel = Panel(
        table,
        title=f"[bold {CYAN}]Creek Wearable CmdId Table[/] [dim]({total} matching · {scroll + 1 if total else 0}-{min(scroll + visible_rows, total)})[/]",
        border_style=ACCENT,
        box=box.ROUNDED,
    )
    return panel, selected, scroll


def render_gatt(data: WorkspaceData, query: str) -> RenderableType:
    q = query.strip().lower()
    table = Table(box=box.SIMPLE_HEAD, expand=True, padding=(0, 1))
    table.add_column("Service", style=CYAN, width=32)
    table.add_column("Characteristic", style=MAGENTA, width=30)
    table.add_column("Flags", style=YELLOW, width=28)
    table.add_column("Notes", style=FG, ratio=1)

    for row in data.gatt_rows:
        blob = f"{row.service} {row.characteristic} {row.flags} {row.notes}".lower()
        if q and q not in blob:
            continue
        is_primary = "0ff0" in row.service.lower()
        svc_style = f"bold {GREEN}" if is_primary else CYAN
        table.add_row(Text(row.service, style=svc_style), row.characteristic, row.flags, row.notes)

    bredr = Text()
    bredr.append("00001101 ", style=f"bold {GREEN}")
    bredr.append("SPP   ")
    bredr.append("0000110c/e ", style=CYAN)
    bredr.append("AVRCP   ")
    bredr.append("0000111e ", style=CYAN)
    bredr.append("Handsfree   ")
    bredr.append("00001124 ", style=CYAN)
    bredr.append("HID   ")
    bredr.append("00001132 ", style=CYAN)
    bredr.append("MAP   ")
    bredr.append("00001200 ", style=CYAN)
    bredr.append("PnP")

    layout = Layout()
    layout.split_column(
        Layout(Panel(table, title=f"[bold {CYAN}]Live BLE GATT Table (F4:4E:FD:A2:F2:6F)[/]", border_style=ACCENT, box=box.ROUNDED), ratio=1),
        Layout(Panel(bredr, title=f"[bold {MAGENTA}]Classic BT (BR/EDR) Profiles[/]", border_style=MAGENTA, box=box.ROUNDED), size=3),
    )
    return layout


def render_cloud(
    data: WorkspaceData,
    query: str,
    selected: int,
    scroll: int,
    visible_rows: int,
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
    table.add_column("Group", style=MAGENTA, width=28)
    table.add_column("Path", style=CYAN, ratio=1)
    table.add_column("Notes", style=MUTED, ratio=1)

    for offset, entry in enumerate(items[scroll : scroll + visible_rows]):
        idx = scroll + offset
        row_style = f"bold #1a1b26 on {ACCENT}" if idx == selected else ""
        table.add_row(entry.group[:26], entry.path, entry.notes, style=row_style)

    panel = Panel(
        table,
        title=f"[bold {CYAN}]Cloud HTTP API Endpoints[/] [dim]({total} matching · {scroll + 1 if total else 0}-{min(scroll + visible_rows, total)})[/]",
        border_style=ACCENT,
        box=box.ROUNDED,
    )
    return panel, selected, scroll


def render_auth_flow(has_token: bool) -> RenderableType:
    # Left column: flow steps
    flow = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    flow.add_column("Step", style=CYAN, width=10)
    flow.add_column("Detail", style=FG, ratio=1)
    flow.add_row("1. Client", "POST /service-user/v2/authManager/login  (BaseRequest → POST)")
    flow.add_row("   Alt", "POST /service-user/v1/auth/login  (legacy email login)")
    flow.add_row("2. Headers", "Lang-Code: en   ·   Content-Type: application/json")
    flow.add_row("3. Body", "account, authTypeEnum (\"2\"=email), customerCode, key, mobileId, password")
    flow.add_row("4. Key", "Global.encryptAppKey() → bcrypt (DBCrypt.hashpw + gensaltWithRounds)")
    flow.add_row("5. Pass", "EncryptPasswordEx.encryptPassword() → sha256/md5 + RSA + Base64")
    flow.add_row("6. Token", "Response data.tokenInfo → stored in memory as Authorization header")
    flow.add_row("7. Call", "POST /service-device/v1/upgrade  (with Authorization + Lang-Code)")
    flow.add_row("8. OpenSDK", "POST open.creekcould.com/v1/upgrade  (uses keyId header instead)")

    # Right column: session state & security notes
    state = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    state.add_column("Key", style=MUTED, width=18)
    state.add_column("Value", style=FG)
    state.add_row(
        "Session",
        Text("● Signed in (memory only)" if has_token else "○ Signed out (press 't' to sign in)", style=GREEN if has_token else YELLOW),
    )
    state.add_row("Persistence", "Memory only (never written to disk)")
    state.add_row("Sign Out", "Press 't' then submit empty email")
    state.add_row("Crypto Config", "Env vars or tui/local_config.json (gitignored)")
    state.add_row("Unauth Result", "HTTP 200 {code: 401, message: \"Unauthorized, Please login.\"}")
    state.add_row("OpenSDK Result", "HTTP 200 {code: 517, message: \"keyId不能为空\"}")

    # Bottom: DeviceUpgradeRequestModel schema
    schema = Text()
    schema.append("POST https://cloud-global.creekcould.com/service-device/v1/upgrade\n", style=f"bold {CYAN}")
    schema.append("{\n", style=MUTED)
    fields = [
        ("appName", "\"Fitbeing\""),
        ("appVersion", "\"2.8.15\""),
        ("firmwareId", "4058  (BLE hw ID · cloud model ID: 4564058)"),
        ("firmwareVersion", "\"<current_fw_version>\""),
        ("libraryVersion", "\"\""),
        ("macId", "\"F4:4E:FD:A2:F2:6F\""),
        ("phoneModel", "\"Android\""),
        ("phoneSystem", "\"Android\""),
        ("recoverFlag", "0"),
        ("appFrameVersion", "\"\""),
        ("popupNum", "0"),
        ("upgradeType", "\"\""),
    ]
    for k, v in fields:
        schema.append(f'  "{k}"', style=MAGENTA)
        schema.append(": ", style=MUTED)
        schema.append(f"{v}\n", style=GREEN)
    schema.append("}", style=MUTED)

    top = Layout()
    top.split_row(
        Layout(Panel(flow, title=f"[bold {CYAN}]FitBeing Auth & Upgrade Flow[/]", border_style=ACCENT, box=box.ROUNDED), ratio=3),
        Layout(Panel(state, title=f"[bold {MAGENTA}]Session State[/]", border_style=MAGENTA, box=box.ROUNDED), ratio=2),
    )

    layout = Layout()
    layout.split_column(
        Layout(top, size=14),
        Layout(Panel(schema, title=f"[bold {YELLOW}]DeviceUpgradeRequestModel.toJson() Schema[/]", border_style=YELLOW, box=box.ROUNDED, padding=(0, 1)), ratio=1),
    )
    return layout


def render_tools(
    actions: list[ToolAction],
    selected: int,
    output_title: str,
    output_body: str,
    output_ok: bool,
) -> RenderableType:
    menu = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    menu.add_column("Item", ratio=1)
    for idx, act in enumerate(actions):
        t = Text()
        if idx == selected:
            t.append("▸ ", style=f"bold #1a1b26")
            t.append(act.title, style="bold #1a1b26")
            row_style = f"on {CYAN}"
        else:
            t.append("  ", style=MUTED)
            t.append(act.title, style=f"bold {FG}")
            row_style = ""
        t.append(f"\n   {act.description}", style="#1a1b26" if idx == selected else MUTED)
        menu.add_row(t, style=row_style)

    out_color = GREEN if output_ok else RED
    out_panel = Panel(
        Text(output_body or "Press Enter to run the selected read-only tool.", style=FG if output_body else MUTED),
        title=f"[bold {out_color}]{output_title or 'Output'}[/]",
        border_style=out_color if output_body else MUTED,
        box=box.ROUNDED,
        padding=(0, 1),
    )

    layout = Layout()
    layout.split_row(
        Layout(Panel(menu, title=f"[bold {CYAN}]Read-Only Tools (Enter to Run)[/]", border_style=ACCENT, box=box.ROUNDED), ratio=2),
        Layout(out_panel, ratio=3),
    )
    return layout


def render_docs(
    data: WorkspaceData,
    selected: int,
    doc_scroll: int,
) -> tuple[RenderableType, int, int]:
    docs = data.doc_files
    selected = max(0, min(selected, max(0, len(docs) - 1)))

    menu = Table(box=box.SIMPLE, show_header=False, expand=True, padding=(0, 1))
    menu.add_column("File", ratio=1)
    for idx, p in enumerate(docs):
        style = f"bold #1a1b26 on {CYAN}" if idx == selected else FG
        prefix = "▸ " if idx == selected else "  "
        menu.add_row(f"{prefix}{p.name}", style=style)

    preview: RenderableType = Text("No docs found.", style=MUTED)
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
        Layout(Panel(menu, title=f"[bold {MAGENTA}]notes/[/]", border_style=MAGENTA, box=box.ROUNDED), size=34),
        Layout(Panel(preview, title=f"[bold {CYAN}]{title}[/] [dim](line {doc_scroll + 1})[/]", border_style=ACCENT, box=box.ROUNDED, padding=(0, 1)), ratio=1),
    )
    return layout, selected, doc_scroll
