"""Interactive keyboard-driven event loop for the FitBeing / Btalk 3 GPS TUI."""

from __future__ import annotations

import getpass
import os
import sys
import time

if os.name == "nt":
    import msvcrt
else:
    import select
    import termios
    import tty

from rich.console import Console
from rich.layout import Layout
from rich.live import Live

from tui.actions import ToolAction, get_tool_actions, run_action
from tui.auth import login_with_credentials
from tui.config import (
    BASE_URLS,
    FIRMWARE_IDS,
    LANGUAGES,
    METHODS,
    THEME_ORDER,
    TuiConfig,
)
from tui.data import CapturedFrame, WorkspaceData, load_btsnoop_frames, load_workspace
from tui.views import (
    SETTINGS_ITEMS,
    TABS,
    render_auth_flow,
    render_cloud,
    render_cmd_ids,
    render_docs,
    render_footer,
    render_frames,
    render_gatt,
    render_header,
    render_overview,
    render_settings,
    render_tools,
)


def _read_key(fd: int | None, timeout: float = 0.25) -> str | None:
    if os.name == "nt":
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if msvcrt.kbhit():
                ch = msvcrt.getwch()
                if ch in ("\x00", "\xe0"):
                    ext = msvcrt.getwch()
                    return {
                        "H": "UP",
                        "P": "DOWN",
                        "M": "RIGHT",
                        "K": "LEFT",
                        "I": "PGUP",
                        "Q": "PGDN",
                    }.get(ext)
                if ch in ("\r", "\n"):
                    return "ENTER"
                if ch == "\t":
                    return "TAB"
                if ch in ("\x08", "\x7f"):
                    return "BACKSPACE"
                if ch == "\x03":
                    return "CTRL_C"
                if ch == "\x1b":
                    return "ESC"
                return ch
            time.sleep(0.02)
        return None

    assert fd is not None
    r, _, _ = select.select([fd], [], [], timeout)
    if not r:
        return None
    ch = os.read(fd, 1)
    if not ch:
        return None
    if ch == b"\x1b":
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


def _restore_term(fd: int | None, old_attrs: list | None) -> None:
    if os.name != "nt" and fd is not None and old_attrs is not None:
        termios.tcsetattr(fd, termios.TCSADRAIN, old_attrs)


def _cbreak_term(fd: int | None) -> None:
    if os.name != "nt" and fd is not None:
        tty.setcbreak(fd)


def _cycle(options: list[str], current: str, delta: int) -> str:
    if current in options:
        idx = (options.index(current) + delta) % len(options)
        return options[idx]
    return options[0]


class FitBeingTUI:
    def __init__(self) -> None:
        self.console = Console()
        self.config: TuiConfig = TuiConfig.load()
        self.data: WorkspaceData = load_workspace()
        self.session_token: str | None = None
        self.actions: list[ToolAction] = get_tool_actions(self.session_token, self.config)
        self.active_tab = 0
        self.searching = False
        self.search_query = ""
        self.pending_prompt: str | None = None  # "login" | "setting"
        self.status = f"Theme: {self.config.theme}"
        self.status_ok = True

        self.cmd_sel = 0
        self.cmd_scroll = 0
        self.cloud_sel = 0
        self.cloud_scroll = 0
        self.tool_sel = 0
        self.tool_out_title = "Output"
        self.tool_out_body = ""
        self.tool_out_ok = True
        self.tool_out_scroll = 0
        self.tool_focus_output = False
        self.confirm_action: ToolAction | None = None
        self.doc_sel = 0
        self.doc_scroll = 0
        self.settings_sel = 0
        self.frames: list[CapturedFrame] | None = None
        self.frame_sel = 0
        self.frame_scroll = 0

    def _visible_rows(self) -> int:
        return max(8, self.console.size.height - 13)

    def _refresh_actions(self) -> None:
        self.actions = get_tool_actions(self.session_token, self.config)

    def build_layout(self) -> Layout:
        root = Layout()
        th = self.config.palette
        vis = self._visible_rows()
        if self.active_tab == 0:
            body = render_overview(self.data, self.config)
        elif self.active_tab == 1:
            body, self.cmd_sel, self.cmd_scroll = render_cmd_ids(
                self.data, self.search_query, self.cmd_sel, self.cmd_scroll, vis, th
            )
        elif self.active_tab == 2:
            body = render_gatt(self.data, self.search_query, self.config)
        elif self.active_tab == 3:
            body, self.cloud_sel, self.cloud_scroll = render_cloud(
                self.data, self.search_query, self.cloud_sel, self.cloud_scroll, vis, th
            )
        elif self.active_tab == 4:
            body = render_auth_flow(bool(self.session_token), self.config)
        elif self.active_tab == 5:
            body, self.tool_out_scroll = render_tools(
                self.actions,
                self.tool_sel,
                self.tool_out_title,
                self.tool_out_body,
                self.tool_out_ok,
                self.tool_out_scroll,
                self.tool_focus_output,
                self.confirm_action,
                th,
            )
        elif self.active_tab == 6:
            body, self.doc_sel, self.doc_scroll = render_docs(
                self.data, self.doc_sel, self.doc_scroll, th
            )
        elif self.active_tab == 7:
            body = render_settings(self.config, self.settings_sel)
        else:
            if self.frames is None:
                self.frames = load_btsnoop_frames()
            body, self.frame_sel, self.frame_scroll = render_frames(
                self.frames, self.search_query, self.frame_sel, self.frame_scroll, vis, th
            )

        root.split_column(
            Layout(render_header(self.active_tab, self.search_query, self.searching, bool(self.session_token), self.config), size=4),
            Layout(body, ratio=1),
            Layout(render_footer(self.active_tab, self.status, self.status_ok, th), size=3),
        )
        return root

    def _cycle_setting(self, delta: int) -> None:
        field_name = SETTINGS_ITEMS[self.settings_sel][0]
        presets = {
            "theme": THEME_ORDER,
            "base_url": BASE_URLS,
            "firmware_id": FIRMWARE_IDS,
            "language": LANGUAGES,
            "upgrade_method": METHODS,
        }
        if field_name in presets:
            new_val = _cycle(presets[field_name], str(getattr(self.config, field_name)), delta)
            setattr(self.config, field_name, new_val)
            self.config.save()
            self._refresh_actions()
            self.status = f"{field_name} → {new_val}"
            self.status_ok = True
        else:
            self.status = "Press Enter to edit"
            self.status_ok = True

    def _handle_key(self, key: str) -> bool:
        if key == "CTRL_C":
            return False

        if self.confirm_action is not None:
            if key in ("y", "Y", "ENTER"):
                act = self.confirm_action
                self.confirm_action = None
                self._execute_action(act)
            elif key in ("n", "N", "ESC"):
                self.confirm_action = None
                self.status = "Cancelled"
                self.status_ok = True
            return True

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
        if key == "c":
            self.config.theme = _cycle(THEME_ORDER, self.config.theme, 1)
            self.config.save()
            self.status = f"Theme → {self.config.theme}"
            self.status_ok = True
            return True
        if key == "r":
            self.data = load_workspace()
            self.config = TuiConfig.load()
            self._refresh_actions()
            self.status = "Reloaded"
            self.status_ok = True
            return True
        if key == "t":
            self.pending_prompt = "login"
            return True
        if key == "o" and self.active_tab == 5:
            self.tool_focus_output = not self.tool_focus_output
            self.status = "Output scroll focused" if self.tool_focus_output else "Tool list focused"
            self.status_ok = True
            return True
        if key in ("1", "2", "3", "4", "5", "6", "7", "8", "9"):
            self.active_tab = int(key) - 1
            self.status = TABS[self.active_tab][1]
            self.status_ok = True
            return True
        if key == "TAB":
            self.active_tab = (self.active_tab + 1) % len(TABS)
            return True
        if key == "SHIFT_TAB":
            self.active_tab = (self.active_tab - 1) % len(TABS)
            return True

        if self.active_tab == 7 and key in ("LEFT", "RIGHT", "h", "l", " "):
            self._cycle_setting(-1 if key in ("LEFT", "h") else 1)
            return True

        if key in ("RIGHT", "l"):
            self.active_tab = (self.active_tab + 1) % len(TABS)
        elif key in ("LEFT", "h"):
            self.active_tab = (self.active_tab - 1) % len(TABS)
        elif key in ("DOWN", "j"):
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
            if self.tool_focus_output or abs(delta) >= 10:
                self.tool_out_scroll = max(0, self.tool_out_scroll + delta)
            else:
                self.tool_sel = (self.tool_sel + delta) % max(1, len(self.actions))
        elif self.active_tab == 6:
            if abs(delta) >= 10:
                self.doc_scroll = max(0, self.doc_scroll + delta)
            else:
                self.doc_sel = max(0, min(self.doc_sel + delta, max(0, len(self.data.doc_files) - 1)))
                self.doc_scroll = 0
        elif self.active_tab == 7:
            self.settings_sel = (self.settings_sel + delta) % len(SETTINGS_ITEMS)
        elif self.active_tab == 8:
            self.frame_sel += delta

    def _execute_action(self, action: ToolAction) -> None:
        self.status = f"Running {action.title}..."
        ok, out = run_action(action)
        self.tool_out_title = f"{'✓' if ok else '✗'} {action.title}"
        self.tool_out_body = out
        self.tool_out_ok = ok
        self.tool_out_scroll = 0
        self.status = f"{'Done' if ok else 'Failed'}: {action.title}"
        self.status_ok = ok

    def _activate(self) -> None:
        if self.active_tab == 5 and self.actions:
            action = self.actions[self.tool_sel]
            if action.requires_confirm:
                self.confirm_action = action
                self.status = "Press y to confirm or n to cancel"
                self.status_ok = True
                return
            self._execute_action(action)
        elif self.active_tab == 6:
            self.doc_scroll += 12
        elif self.active_tab == 7:
            self.pending_prompt = "setting"

    def _run_login_prompt(self, fd: int | None, old_attrs: list | None) -> None:
        _restore_term(fd, old_attrs)
        try:
            email = input("FitBeing Email (empty to sign out): ").strip()
            if not email:
                self.session_token = None
                self._refresh_actions()
                self.status = "Signed out"
                self.status_ok = True
                return
            password = getpass.getpass("FitBeing Password: ")
            res = login_with_credentials(
                email,
                password,
                base_url=self.config.base_url,
                language=self.config.language,
            )
            self.tool_out_title = "✓ Login" if res.ok else "✗ Login"
            self.tool_out_body = res.message
            self.tool_out_ok = res.ok
            if res.ok and res.token:
                self.session_token = res.token
                if res.domain:
                    self.config.base_url = res.domain.rstrip("/")
                    self.config.save()
                self._refresh_actions()
                self.status = f"Signed in ({res.country_code or 'ok'})"
                self.status_ok = True
            else:
                self.status = "Login failed (see Tools)"
                self.status_ok = False
                self.active_tab = 5
        except (EOFError, KeyboardInterrupt):
            self.status = "Login cancelled"
            self.status_ok = False
        finally:
            _cbreak_term(fd)

    def _run_setting_prompt(self, fd: int | None, old_attrs: list | None) -> None:
        _restore_term(fd, old_attrs)
        field_name, label, _ = SETTINGS_ITEMS[self.settings_sel]
        cur = str(getattr(self.config, field_name))
        try:
            val = input(f"{label} [{cur}]: ").strip()
            if val or field_name == "firmware_version":
                setattr(self.config, field_name, val)
                self.config.save()
                self._refresh_actions()
                self.status = f"Saved {label}"
                self.status_ok = True
            else:
                self.status = "Unchanged"
                self.status_ok = True
        except (EOFError, KeyboardInterrupt):
            self.status = "Cancelled"
            self.status_ok = False
        finally:
            _cbreak_term(fd)

    def run(self) -> None:
        if not sys.stdin.isatty():
            self.console.print(self.build_layout())
            return

        fd: int | None = None if os.name == "nt" else sys.stdin.fileno()
        old_attrs: list | None = None if os.name == "nt" else termios.tcgetattr(fd)
        try:
            _cbreak_term(fd)
            while True:
                if self.pending_prompt == "login":
                    self.pending_prompt = None
                    self._run_login_prompt(fd, old_attrs)
                elif self.pending_prompt == "setting":
                    self.pending_prompt = None
                    self._run_setting_prompt(fd, old_attrs)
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
                            if self.pending_prompt:
                                break
                            live.update(self.build_layout(), refresh=True)
        finally:
            _restore_term(fd, old_attrs)
