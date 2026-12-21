"""User-configurable settings and Charmbracelet-inspired color themes."""

from __future__ import annotations

import json
from dataclasses import asdict, dataclass
from pathlib import Path

SETTINGS_PATH = Path(__file__).resolve().parent / "settings.json"


@dataclass(frozen=True)
class Theme:
    name: str
    accent: str
    primary: str
    secondary: str
    success: str
    warning: str
    danger: str
    muted: str
    fg: str
    bg_dark: str


THEMES: dict[str, Theme] = {
    "bubblegum": Theme(
        name="bubblegum",
        accent="#ff79c6",      # hot bubblegum pink
        primary="#8be9fd",     # electric sky cyan
        secondary="#bd93f9",   # soft lavender
        success="#50fa7b",     # mint green
        warning="#ffb86c",     # peach
        danger="#ff5555",      # coral red
        muted="#6272a4",       # muted slate blue
        fg="#f8f8f2",          # soft white
        bg_dark="#1e1b2e",     # deep plum
    ),
    "catppuccin": Theme(
        name="catppuccin",
        accent="#cba6f7",      # mauve
        primary="#94e2d5",     # teal
        secondary="#f5c2e7",   # flamingo pink
        success="#a6e3a1",     # sage green
        warning="#fab387",     # peach
        danger="#f38ba8",      # rose
        muted="#6c7086",       # overlay
        fg="#cdd6f4",          # text
        bg_dark="#1e1e2e",     # base
    ),
    "tokyonight": Theme(
        name="tokyonight",
        accent="#7aa2f7",      # blue
        primary="#7dcfff",     # cyan
        secondary="#bb9af7",   # purple
        success="#9ece6a",     # green
        warning="#e0af68",     # amber
        danger="#f7768e",      # red
        muted="#565f89",       # comment
        fg="#c0caf5",          # foreground
        bg_dark="#1a1b26",     # storm
    ),
    "gruvbox": Theme(
        name="gruvbox",
        accent="#fe8019",      # orange
        primary="#8ec07c",     # aqua
        secondary="#d3869b",   # purple
        success="#b8bb26",     # bright green
        warning="#fabd2f",     # yellow
        danger="#fb4934",      # bright red
        muted="#928374",       # gray
        fg="#ebdbb2",          # cream
        bg_dark="#282828",     # dark
    ),
}

THEME_ORDER = list(THEMES.keys())

BASE_URLS = [
    "https://cloud-frankfurt.creekcould.com",
    "https://cloud-ohio.creekcould.com",
    "https://cloud-global.creekcould.com",
    "https://cloud-hk.creekcould.com/fitbeing",
    "https://open.creekcould.com",
]

LANGUAGES = ["en", "tr", "zh", "de", "fr", "es"]
FIRMWARE_IDS = ["4058", "4564058"]
METHODS = ["POST", "GET"]


@dataclass
class TuiConfig:
    theme: str = "bubblegum"
    base_url: str = "https://cloud-frankfurt.creekcould.com"
    firmware_id: str = "4058"
    firmware_version: str = ""
    watch_mac: str = "F4:4E:FD:A2:F2:6F"
    language: str = "en"
    upgrade_method: str = "POST"

    @property
    def palette(self) -> Theme:
        return THEMES.get(self.theme, THEMES["bubblegum"])

    def save(self) -> None:
        try:
            SETTINGS_PATH.write_text(json.dumps(asdict(self), indent=2) + "\n", encoding="utf-8")
        except OSError:
            pass

    @classmethod
    def load(cls) -> "TuiConfig":
        if not SETTINGS_PATH.exists():
            return cls()
        try:
            raw = json.loads(SETTINGS_PATH.read_text(encoding="utf-8"))
            valid = {k: v for k, v in raw.items() if k in cls.__dataclass_fields__}
            return cls(**valid)
        except (OSError, json.JSONDecodeError, TypeError):
            return cls()
