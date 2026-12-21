"""Interactive keyboard-driven event loop for the FitBeing / Btalk 3 GPS TUI."""

from __future__ import annotations

import getpass
import os
import select
import sys
import termios
import tty

from rich.console import Console
from rich.layout import Layout
from rich.live import Live

from tui.actions import ToolAction, get_tool_actions, run_action
from tui.auth import login_with_credentials
from tui.data import WorkspaceData, load_workspace
from tui.views import (
    TABS,
    render_auth_flow,
    render_cloud,
    render_cmd_ids,
    render_docs,
    render_footer,
    render_gatt,
    render_header,
    render_overview,
    render_tools,
)


def _read_key(fd: int, timeout: float = 0.25) -> str | None:
    r, _, _ = select.select([fd], [], [], timeout)
    if not r:
        return None
    ch = os.read(fd, 1)
    if not ch:
        return None
    if ch == b"\x1b":
        # Possible escape sequence
        r2, _, _ = select.select([fd], [], [], 0.03)
        if not r2:
            return "ESC"
        seq = os.read(fd, 8)
        mapping = {
            b"[A": "UP",
            b"[B": "DOWN",
            b"[C": "RIGHT",
            b"[D": "LEFT",
            b"[5~": "PGUP",
            b"[6~": "PGDN",
            b"[Z": "SHIFT_TAB",
        }
        return mapping.get(seq, "ESC")
    if ch in (b"\r", b"\n"):
        return "ENTER"
    if ch == b"\t":
        return "TAB"
    if ch in (b"\x7f", b"\x08"):
        return "BACKSPACE"
    if ch == b"\x03":
        return "CTRL_C"
    try:
        return ch.decode("utf-8")
    except UnicodeDecodeError:
        return None


class FitBeingTUI:
    def __init__(self) -> None:
        self.console = Console()
        self.data: WorkspaceData = load_workspace()
        self.session_token: str | None = None
        self.actions: list[ToolAction] = get_tool_actions(self.session_token)
        self.active_tab = 0
        self.searching = False
        self.search_query = ""
        self.pending_token_prompt = False
        self.status = "Ready"
        self.status_ok = True

        # Per-tab selection & scroll state
        self.cmd_sel = 0
        self.cmd_scroll = 0
        self.cloud_sel = 0
        self.cloud_scroll = 0
        self.tool_sel = 0
        self.tool_out_title = "Output"
        self.tool_out_body = ""
        self.tool_out_ok = True
        self.doc_sel = 0
        self.doc_scroll = 0

    def _visible_rows(self) -> int:
        return max(8, self.console.size.height - 13)

    def build_layout(self) -> Layout:
        root = Layout()
        vis = self._visible_rows()
        if self.active_tab == 0:
            body = render_overview(self.data)
        elif self.active_tab == 1:
            body, self.cmd_sel, self.cmd_scroll = render_cmd_ids(
                self.data, self.search_query, self.cmd_sel, self.cmd_scroll, vis
            )
        elif self.active_tab == 2:
            body = render_gatt(self.data, self.search_query)
        elif self.active_tab == 3:
            body, self.cloud_sel, self.cloud_scroll = render_cloud(
                self.data, self.search_query, self.cloud_sel, self.cloud_scroll, vis
            )
        elif self.active_tab == 4:
            body = render_auth_flow(bool(self.session_token))
        elif self.active_tab == 5:
            body = render_tools(
                self.actions,
                self.tool_sel,
                self.tool_out_title,
                self.tool_out_body,
                self.tool_out_ok,
            )
        else:
            body, self.doc_sel, self.doc_scroll = render_docs(
                self.data, self.doc_sel, self.doc_scroll
            )

        root.split_column(
            Layout(render_header(self.active_tab, self.search_query, self.searching, bool(self.session_token)), size=4),
            Layout(body, ratio=1),
            Layout(render_footer(self.status, self.status_ok), size=3),
        )
        return root

    def _handle_key(self, key: str) -> bool:
        if key == "CTRL_C":
            return False

        if self.searching:
            if key in ("ENTER", "ESC"):
                self.searching = False
                if key == "ESC":
                    self.search_query = ""
                self.cmd_sel = self.cmd_scroll = 0
                self.cloud_sel = self.cloud_scroll = 0
                return True
            if key == "BACKSPACE":
                self.search_query = self.search_query[:-1]
                self.cmd_sel = self.cmd_scroll = 0
                self.cloud_sel = self.cloud_scroll = 0
                return True
            if len(key) == 1 and key.isprintable():
                self.search_query += key
                self.cmd_sel = self.cmd_scroll = 0
                self.cloud_sel = self.cloud_scroll = 0
            return True

        if key == "q":
            return False
        if key == "ESC":
            self.search_query = ""
            self.status = "Filter cleared"
            self.status_ok = True
            return True
        if key == "/":
            self.searching = True
            return True
        if key == "r":
            self.data = load_workspace()
            self.actions = get_tool_actions(self.session_token)
            self.status = "Workspace reloaded"
            self.status_ok = True
            return True
        if key == "t":
            self.pending_token_prompt = True
            return True
        if key in ("1", "2", "3", "4", "5", "6", "7"):
            self.active_tab = int(key) - 1
            self.status = TABS[self.active_tab][1]
            self.status_ok = True
            return True
        if key in ("TAB", "RIGHT"):
            self.active_tab = (self.active_tab + 1) % len(TABS)
            return True
        if key in ("SHIFT_TAB", "LEFT"):
            self.active_tab = (self.active_tab - 1) % len(TABS)
            return True

        if key in ("DOWN", "j"):
            self._move(1)
        elif key in ("UP", "k"):
            self._move(-1)
        elif key == "PGDN":
            self._move(10)
        elif key == "PGUP":
            self._move(-10)
        elif key == "ENTER":
            self._activate()
        return True

    def _move(self, delta: int) -> None:
        if self.active_tab == 1:
            self.cmd_sel += delta
        elif self.active_tab == 3:
            self.cloud_sel += delta
        elif self.active_tab == 5:
            self.tool_sel = (self.tool_sel + delta) % max(1, len(self.actions))
        elif self.active_tab == 6:
            if abs(delta) >= 10:
                self.doc_scroll = max(0, self.doc_scroll + delta)
            else:
                self.doc_sel = max(0, min(self.doc_sel + delta, max(0, len(self.data.doc_files) - 1)))
                self.doc_scroll = 0

    def _activate(self) -> None:
        if self.active_tab == 5 and self.actions:
            action = self.actions[self.tool_sel]
            self.status = f"Running: {action.title}..."
            ok, out = run_action(action)
            self.tool_out_title = f"{'✓' if ok else '✗'} {action.title}"
            self.tool_out_body = out
            self.tool_out_ok = ok
            self.status = f"{'Done' if ok else 'Failed'}: {action.title}"
            self.status_ok = ok
        elif self.active_tab == 6:
            self.doc_scroll += 12

    def _prompt_token(self, fd: int, old_attrs: list) -> None:
        termios.tcsetattr(fd, termios.TCSADRAIN, old_attrs)
        try:
            email = input("FitBeing Email (empty to sign out): ").strip()
            if not email:
                self.session_token = None
                self.actions = get_tool_actions(None)
                self.status = "Signed out (session cleared)"
                self.status_ok = True
                return
            password = getpass.getpass("FitBeing Password: ")
            res = login_with_credentials(email, password)
            self.tool_out_title = "✓ Login" if res.ok else "✗ Login"
            self.tool_out_body = res.message
            self.tool_out_ok = res.ok
            if res.ok and res.token:
                self.session_token = res.token
                self.actions = get_tool_actions(self.session_token)
                self.status = f"Signed in as {email}"
                self.status_ok = True
            else:
                self.status = "Login failed (see Tools output)"
                self.status_ok = False
                self.active_tab = 5
        except (EOFError, KeyboardInterrupt):
            self.status = "Login cancelled"
            self.status_ok = False
        finally:
            tty.setcbreak(fd)

    def run(self) -> None:
        if not sys.stdin.isatty():
            self.console.print(self.build_layout())
            return

        fd = sys.stdin.fileno()
        old_attrs = termios.tcgetattr(fd)
        try:
            tty.setcbreak(fd)
            while True:
                if self.pending_token_prompt:
                    self.pending_token_prompt = False
                    self._prompt_token(fd, old_attrs)
                with Live(
                    self.build_layout(),
                    console=self.console,
                    screen=True,
                    auto_refresh=False,
                ) as live:
                    while True:
                        key = _read_key(fd)
                        if key is not None:
                            if not self._handle_key(key):
                                return
                            if self.pending_token_prompt:
                                break
                            live.update(self.build_layout(), refresh=True)
        finally:
            termios.tcsetattr(fd, termios.TCSADRAIN, old_attrs)
