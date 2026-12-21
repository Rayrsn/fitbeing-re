#!/usr/bin/env python3
"""Procedural generator for 6 bespoke Fallout-inspired Krono watch faces.

1. Krono Pip-Boy 3000  (Krono_PipBoy3000_01) - Phosphor-green CRT + Vault mascot
2. Krono New Vegas Pip (Krono_PipAmber_01)   - Warm amber CRT + framed stat boxes
3. Krono Vault 33      (Krono_VaultDoor_01)  - Gunmetal gear blast door analog
4. Krono Power Armor   (Krono_PowerArmor_01) - T-60 amber/cyan helmet HUD
5. Krono Nuka-Cola     (Krono_NukaCola_01)   - Crimped red bottle cap analog
6. Krono Vault-Tec     (Krono_VaultTec_01)   - Retro corporate blue/yellow digital

Target: Zeblaze Btalk 3 GPS (466x466 round AMOLED, Actions ATS3085S / Creek OS).
"""

from __future__ import annotations

import json
import math
import shutil
import zipfile
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
CUSTOM_ROOT = REPO_ROOT / "watchfaces" / "custom"

SIZE = 466
CENTER = 233
SS = 4
HI = SIZE * SS
HC = CENTER * SS

FONT_BOLD = "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf"
FONT_MONO = "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf"
FONT_HEAVY = "/usr/share/fonts/TTF/FiraSans-Heavy.ttf"
FONT_COMP_HEAVY = "/usr/share/fonts/TTF/FiraSansCompressed-Heavy.ttf"
FONT_SERIF_BOLD = "/usr/share/fonts/gsfonts/P052-Bold.otf"


def radial_coords() -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    yy, xx = np.mgrid[0:HI, 0:HI].astype(np.float32)
    dx = xx - HC
    dy = yy - HC
    r = np.sqrt(dx * dx + dy * dy) / HC
    theta = np.arctan2(dy, dx)
    return xx, yy, r, theta


def circular_mask(img: Image.Image) -> Image.Image:
    mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(mask).ellipse([1, 1, SIZE - 2, SIZE - 2], fill=255)
    out = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    out.paste(img.convert("RGBA"), (0, 0), mask)
    return out


def render_digits(
    out_dir: Path,
    prefix: str,
    w: int,
    h: int,
    font_size: int,
    color: tuple[int, int, int, int],
    *,
    font_path: str = FONT_BOLD,
    include_pct: bool = True,
) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    font = ImageFont.truetype(font_path, font_size * SS)
    chars = [str(i) for i in range(10)] + (["%"] if include_pct else [])
    for idx, ch in enumerate(chars):
        img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
        ImageDraw.Draw(img, "RGBA").text((w * SS / 2, h * SS / 2), ch, font=font, fill=color, anchor="mm")
        img.resize((w, h), Image.Resampling.LANCZOS).save(out_dir / f"{prefix}_{idx}_8888.png")


def render_weekdays(
    out_dir: Path,
    w: int,
    h: int,
    font_size: int,
    color: tuple[int, int, int, int],
    weekend_color: tuple[int, int, int, int],
    *,
    font_path: str = FONT_BOLD,
) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    font = ImageFont.truetype(font_path, font_size * SS)
    days = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"]
    for idx, day in enumerate(days):
        img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
        ImageDraw.Draw(img, "RGBA").text((w * SS / 2, h * SS / 2), day, font=font, fill=weekend_color if idx >= 5 else color, anchor="mm")
        img.resize((w, h), Image.Resampling.LANCZOS).save(out_dir / f"Week_{idx}_8888.png")


def paste_rotated(base: Image.Image, hand: Image.Image, pivot_x: int, pivot_y: int, angle_deg: float) -> None:
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    canvas.paste(hand, (CENTER - pivot_x, CENTER - pivot_y), hand)
    rot = canvas.rotate(-angle_deg, resample=Image.Resampling.BICUBIC, center=(CENTER, CENTER))
    base.alpha_composite(rot)


def make_hand(w: int, h: int, px: int, py: int, draw_fn) -> Image.Image:
    img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
    draw_fn(ImageDraw.Draw(img, "RGBA"), px * SS, py * SS)
    return img.resize((w, h), Image.Resampling.LANCZOS)


def pointer_item(p_type: str, pic: str, w: int, h: int, cx: int, cy: int, rot: int) -> dict[str, Any]:
    return {
        "widget": "pointer",
        "type": p_type,
        "x": CENTER - cx,
        "y": CENTER - cy,
        "w": SIZE,
        "h": SIZE,
        "picture": pic,
        "rotation": rot,
        "centerx": cx,
        "centery": cy,
        "start_angle": 0,
        "end_angle": 360,
        "start_value": 0,
        "end_value": 360,
    }


def package_face(
    dial_name: str,
    display_name: str,
    dial_type: int,
    bg_rgb: Image.Image,
    preview_rgba: Image.Image,
    items: list[dict[str, Any]],
    fade_items: list[dict[str, Any]],
    folders: list[str],
    fade_folders: list[str],
    asset_fn,
) -> dict[str, Any]:
    out_dir = CUSTOM_ROOT / dial_name
    fw_dir = out_dir / "extracted" / "firmware"
    if out_dir.exists():
        shutil.rmtree(out_dir)
    fw_dir.mkdir(parents=True, exist_ok=True)

    bg_rgb.save(fw_dir / "BG_0565.bmp", format="BMP")
    asset_fn(fw_dir)

    prev = circular_mask(preview_rgba)
    prev.save(out_dir / "preview.png")

    prev_rgb = Image.new("RGB", (SIZE, SIZE), (0, 0, 0))
    prev_rgb.paste(prev, (0, 0), prev)
    prev_rgb.resize((256, 256), Image.Resampling.LANCZOS).save(fw_dir / "preview_0565.bmp", format="BMP")

    dial_json = {
        "frame_version": 1,
        "dial_version": 1,
        "name": dial_name,
        "preview": "preview_0565.bmp",
        "dial_type": dial_type,
        "resolution_ratio": "466x466",
        "platform": "ats3085s",
        "size": 160,
        "describe_name": display_name,
        "enable_pic_compress": 0,
        "item": items,
        "fade_item": fade_items,
    }
    file_json = {
        "item": [{"name": n, "format": "png"} for n in folders],
        "fade_item": [{"name": n, "format": "png"} for n in fade_folders],
    }
    (fw_dir / "dial.json").write_text(json.dumps(dial_json, indent=2), encoding="utf-8")
    (fw_dir / "file.json").write_text(json.dumps(file_json, indent=2), encoding="utf-8")

    zip_path = out_dir / f"{dial_name}.zip"
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for p in sorted(fw_dir.rglob("*")):
            if p.is_file():
                zf.write(p, arcname=str(p.relative_to(out_dir / "extracted")))

    sz = zip_path.stat().st_size
    kb = max(40, sz // 1024)
    print(f"  Built {display_name:22s} -> {zip_path.name} ({kb} KB)")
    return {"name": display_name, "fileName": dial_name, "type": dial_type, "kb": kb, "sz": sz, "_preview": prev}


def paste_vault_boy_crt(bg_img: Image.Image, cx: float, cy: float, target_h: int) -> None:
    """Load real Vault Boy PNG, tint to authentic glowing Pip-Boy phosphor green, and paste."""
    asset = Path(__file__).resolve().parent / "assets" / "vault_boy.png"
    vb = Image.open(asset).convert("RGBA")
    bbox = vb.getbbox()
    if bbox:
        vb = vb.crop(bbox)
    scale = (target_h * SS) / vb.height
    nw = max(1, int(round(vb.width * scale)))
    nh = max(1, int(round(vb.height * scale)))
    vb = vb.resize((nw, nh), Image.Resampling.LANCZOS)

    arr = np.asarray(vb, dtype=np.float32)
    alpha = arr[:, :, 3] / 255.0
    lum = (0.299 * arr[:, :, 0] + 0.587 * arr[:, :, 1] + 0.114 * arr[:, :, 2]) / 255.0
    # High-contrast Pip-Boy phosphor green tint (bright skin/hair/stripe, darker suit, crisp black outlines)
    tone = np.clip((lum - 0.10) * 1.25, 0.0, 1.0)
    tinted = np.zeros_like(arr)
    tinted[:, :, 0] = 28.0 * tone + 8.0 * (tone > 0.72)
    tinted[:, :, 1] = 255.0 * np.power(tone, 0.78)
    tinted[:, :, 2] = 98.0 * tone + 24.0 * (tone > 0.72)
    tinted[:, :, 3] = alpha * 245.0
    vb_green = Image.fromarray(np.clip(tinted, 0, 255).astype(np.uint8), "RGBA")

    px = int(round(cx * SS - nw / 2))
    py = int(round(cy * SS - nh / 2))
    bg_img.paste(vb_green, (px, py), vb_green)


def make_radar_sweep_hand(
    color: tuple[int, int, int],
    *,
    w: int = 48,
    h: int = 224,
    cx: int = 44,
    cy: int = 214,
    beam_len: float = 208.0,
    peak_alpha: int = 128,
    beam_alpha: int = 235,
) -> Image.Image:
    """Compact 48x224 (42 KB raw ARGB8888) phosphor radar sweep pointer strip.

    All stock Btalk 3 GPS pointer sprites are <= 48x288 (54 KB raw). Keeping
    this sprite at 48x224 avoids watch RAM OOM / reboot while still drawing a
    smooth glowing radar beam + exponential trailing phosphor wake!
    """
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    dx = xx - cx  # negative to the left (trailing behind leading beam)
    dy = yy - cy  # negative upward toward 12 o'clock
    dist = np.sqrt(dx * dx + dy * dy)

    in_r = (dist <= beam_len) & (dy <= 0.0) & (dx <= 0.0)
    # Horizontal exponential decay behind leading beam (fades smoothly to 0 before x=0)
    edge_fade = np.clip(xx / 8.0, 0.0, 1.0)
    tip_fade = np.clip((beam_len - dist) / 3.0, 0.0, 1.0)
    trail = np.exp(dx / 15.0) * edge_fade * tip_fade * in_r
    alpha = trail * peak_alpha

    # Bright crisp leading radar beam along x=cx (straight up to 12 o'clock)
    beam_mask = (np.abs(dx) <= 1.5) & (dy <= 0.0) & (dist <= beam_len)
    alpha = np.maximum(alpha, beam_mask * beam_alpha)
    # Small glowing pivot cap at (cx, cy)
    dot_mask = dist <= 3.6
    alpha = np.maximum(alpha, dot_mask * 220.0)

    rgba = np.zeros((h, w, 4), dtype=np.uint8)
    rgba[:, :, 0] = color[0]
    rgba[:, :, 1] = color[1]
    rgba[:, :, 2] = color[2]
    rgba[:, :, 3] = np.clip(alpha, 0, 255).astype(np.uint8)
    return Image.fromarray(rgba, "RGBA")


# ── 1. Krono Pip-Boy 3000 (Phosphor-Green CRT + Vault Mascot + Radar Sweep) ──

def build_pipboy_green() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    scan = (np.sin(yy * 0.65) * 0.5 + 0.5) * 6.0
    glow = np.exp(-r * r * 2.2)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 2 + scan * 0.25
    rgb[:, :, 1] = 16 + scan * 1.4 + 14 * glow
    rgb[:, :, 2] = 6 + scan * 0.35
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    grn = (34, 255, 102, 245)
    dim = (34, 255, 102, 90)
    # Subtle outer radar reticle ring
    d.ellipse([HC - 185 * SS, HC - 185 * SS, HC + 185 * SS, HC + 185 * SS], outline=(34, 255, 102, 42), width=int(1.4 * SS))
    # Top Pip-Boy tab bar
    f_tab = ImageFont.truetype(FONT_MONO, 14 * SS)
    tabs = [("STAT", 122, True), ("INV", 198, False), ("DATA", 270, False), ("MAP", 342, False)]
    for lbl, tx, active in tabs:
        d.text((tx * SS, 82 * SS), lbl, font=f_tab, fill=grn if active else (34, 255, 102, 140), anchor="mm")
        if active:
            d.rounded_rectangle([(tx - 28) * SS, 68 * SS, (tx + 28) * SS, 96 * SS], radius=4 * SS, outline=grn, width=int(2 * SS))
    d.line([(64 * SS, 104 * SS), (402 * SS, 104 * SS)], fill=dim, width=int(1.8 * SS))
    # Static colon on BG
    d.text((166 * SS, 192 * SS), ":", font=ImageFont.truetype(FONT_MONO, 72 * SS), fill=grn, anchor="mm")
    # Real Vault Boy artwork tinted to phosphor green on the right side
    paste_vault_boy_crt(img, 346, 200, 168)
    # Bottom HUD divider + stat labels
    d.line([(64 * SS, 292 * SS), (402 * SS, 292 * SS)], fill=dim, width=int(1.8 * SS))
    f_lb = ImageFont.truetype(FONT_MONO, 14 * SS)
    d.text((126 * SS, 352 * SS), "HP", font=f_lb, fill=grn, anchor="mm")
    d.text((233 * SS, 352 * SS), "AP", font=f_lb, fill=grn, anchor="mm")
    d.text((340 * SS, 352 * SS), "RAD", font=f_lb, fill=grn, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    radar_hand = make_radar_sweep_hand((34, 255, 102), beam_len=196.0, peak_alpha=88, beam_alpha=200)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([10, 10, 456, 456], start=232, end=308, fill=(10, 42, 20, 255), width=6)
    pd.arc([10, 10, 456, 456], start=232, end=298, fill=grn, width=6)
    fh = ImageFont.truetype(FONT_MONO, 72)
    pd.text((104, 194), "10", font=fh, fill=grn, anchor="mm")
    pd.text((228, 194), "09", font=fh, fill=grn, anchor="mm")
    pd.text((166, 260), "MON 21", font=ImageFont.truetype(FONT_MONO, 19), fill=grn, anchor="mm")
    fv = ImageFont.truetype(FONT_MONO, 20)
    pd.text((126, 322), "88%", font=fv, fill=grn, anchor="mm")
    pd.text((233, 322), "6420", font=fv, fill=grn, anchor="mm")
    pd.text((340, 322), "418", font=fv, fill=grn, anchor="mm")
    paste_rotated(prev, radar_hand, 44, 214, 38)

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 52, 84, 72, grn, font_path=FONT_MONO, include_pct=False)
        render_digits(fw / "Sm", "Sm", 16, 24, 20, grn, font_path=FONT_MONO)
        render_weekdays(fw / "Week", 68, 24, 19, grn, grn, font_path=FONT_MONO)
        radar_hand.save(fw / "Seconds_8888.png")

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 232, "end_angle": 308, "fgcolor": "#22FF66", "bgcolor": "#0A2A14", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "text", "type": "hour", "x": 52, "y": 152, "w": 104, "h": 84, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 176, "y": 152, "w": 104, "h": 84, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 108, "y": 248, "w": 68, "h": 24, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 180, "y": 248, "w": 36, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 92, "y": 310, "w": 68, "h": 24, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 189, "y": 310, "w": 88, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 300, "y": 310, "w": 80, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        pointer_item("second", "Seconds_8888.png", 48, 224, 44, 214, 38),
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 52, "y": 152, "w": 104, "h": 84, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 176, "y": 152, "w": 104, "h": 84, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_PipBoy3000_01", "Krono Pip-Boy 3000", 2, bg, prev, items, fade, ["Hr", "Sm", "Week"], ["Hr"], assets)


# ── 2. Krono New Vegas Pip (Warm Amber CRT) ───────────────────────────────────

def build_pipboy_amber() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    scan = (np.sin(yy * 0.65) * 0.5 + 0.5) * 6.0
    glow = np.exp(-r * r * 2.2)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 20 + scan * 1.4 + 16 * glow
    rgb[:, :, 1] = 11 + scan * 0.8 + 9 * glow
    rgb[:, :, 2] = 2 + scan * 0.15
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    amb = (255, 176, 32, 245)
    dim = (255, 176, 32, 95)
    d.text((HC, 72 * SS), "PIP-BOY 3000 · NV", font=ImageFont.truetype(FONT_MONO, 14 * SS), fill=amb, anchor="mm")
    for sx, sy in [(-1, -1), (1, -1), (-1, 1), (1, 1)]:
        bx, by = HC + sx * 164 * SS, (206 + sy * 64) * SS
        d.line([(bx, by), (bx - sx * 24 * SS, by)], fill=amb, width=int(2.4 * SS))
        d.line([(bx, by), (bx, by - sy * 20 * SS)], fill=amb, width=int(2.4 * SS))
    d.text((HC, 202 * SS), ":", font=ImageFont.truetype(FONT_COMP_HEAVY, 94 * SS), fill=amb, anchor="mm")
    # 3 framed stat boxes at bottom
    f_lb = ImageFont.truetype(FONT_MONO, 14 * SS)
    for cx, lbl in [(126, "HP"), (233, "AP"), (340, "KCAL")]:
        d.rounded_rectangle([(cx - 48) * SS, 294 * SS, (cx + 48) * SS, 366 * SS], radius=8 * SS, fill=(28, 16, 4, 220), outline=dim, width=int(1.8 * SS))
        d.text((cx * SS, 348 * SS), lbl, font=f_lb, fill=amb, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([10, 10, 456, 456], start=232, end=308, fill=(44, 28, 8, 255), width=6)
    pd.arc([10, 10, 456, 456], start=232, end=298, fill=amb, width=6)
    pd.text((233, 114), "MON 21", font=ImageFont.truetype(FONT_MONO, 20), fill=amb, anchor="mm")
    fh = ImageFont.truetype(FONT_COMP_HEAVY, 94)
    pd.text((150, 206), "10", font=fh, fill=amb, anchor="mm")
    pd.text((316, 206), "09", font=fh, fill=amb, anchor="mm")
    fv = ImageFont.truetype(FONT_MONO, 20)
    pd.text((126, 318), "88%", font=fv, fill=amb, anchor="mm")
    pd.text((233, 318), "6420", font=fv, fill=amb, anchor="mm")
    pd.text((340, 318), "418", font=fv, fill=amb, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 60, 100, 94, amb, font_path=FONT_COMP_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 16, 24, 20, amb, font_path=FONT_MONO)
        render_weekdays(fw / "Week", 68, 24, 19, amb, amb, font_path=FONT_MONO)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 232, "end_angle": 308, "fgcolor": "#FFB020", "bgcolor": "#2C1C08", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 102, "w": 68, "h": 24, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 249, "y": 102, "w": 36, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 90, "y": 156, "w": 120, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 156, "w": 120, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 92, "y": 306, "w": 68, "h": 24, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 189, "y": 306, "w": 88, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 300, "y": 306, "w": 80, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 90, "y": 156, "w": 120, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 156, "w": 120, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_PipAmber_01", "Krono New Vegas Pip", 1, bg, prev, items, fade, ["Hr", "Sm", "Week"], ["Hr"], assets)


# ── 3. Krono Vault 33 (Gunmetal Gear Blast Door Analog) ───────────────────────

def build_vault_door() -> dict[str, Any]:
    _, _, r, theta = radial_coords()
    # Brushed steel radial door base
    sh = 0.55 + 0.45 * np.cos(2.0 * theta - 0.8)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 66 * sh
    rgb[:, :, 1] = 74 * sh
    rgb[:, :, 2] = 86 * sh
    # Vault blue inner painted door panel
    rgb[r < 0.78] = (20, 69, 140)
    rgb[r < 0.74] = (14, 48, 102)
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    yellow = (250, 204, 21, 255)
    steel = (214, 222, 232, 255)
    # 12 interlocking blast-door gear teeth + rivets
    for i in range(12):
        a = math.radians(i * 30)
        tx, ty = HC + math.cos(a) * 204 * SS, HC + math.sin(a) * 204 * SS
        d.ellipse([tx - 16 * SS, ty - 16 * SS, tx + 16 * SS, ty + 16 * SS], fill=(38, 44, 54, 255), outline=steel, width=int(2.0 * SS))
        rx, ry = HC + math.cos(a) * 166 * SS, HC + math.sin(a) * 166 * SS
        d.ellipse([rx - 4.5 * SS, ry - 4.5 * SS, rx + 4.5 * SS, ry + 4.5 * SS], fill=yellow)
    d.ellipse([HC - 0.76 * HC, HC - 0.76 * HC, HC + 0.76 * HC, HC + 0.76 * HC], outline=yellow, width=int(5.0 * SS))
    # Stenciled Vault number 33
    d.text((HC, 134 * SS), "33", font=ImageFont.truetype(FONT_HEAVY, 56 * SS), fill=yellow, anchor="mm")
    d.rounded_rectangle([170 * SS, 304 * SS, 296 * SS, 344 * SS], radius=8 * SS, fill=(10, 28, 60, 255), outline=yellow, width=int(2 * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(30, 142, 15, 122, lambda dr, px, py: (
        dr.polygon([(px, 12 * SS), (px - 9 * SS, 36 * SS), (px - 8 * SS, py + 12 * SS), (px + 8 * SS, py + 12 * SS), (px + 9 * SS, 36 * SS)], fill=steel, outline=(20, 26, 36, 255), width=int(2 * SS)),
        dr.rectangle([px - 3.5 * SS, 32 * SS, px + 3.5 * SS, py - 24 * SS], fill=yellow),
    ))
    m_hand = make_hand(24, 190, 12, 170, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 7 * SS, 30 * SS), (px - 6 * SS, py + 14 * SS), (px + 6 * SS, py + 14 * SS), (px + 7 * SS, 30 * SS)], fill=steel, outline=(20, 26, 36, 255), width=int(2 * SS)),
        dr.rectangle([px - 2.5 * SS, 28 * SS, px + 2.5 * SS, py - 22 * SS], fill=yellow),
    ))
    s_hand = make_hand(16, 218, 8, 178, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 26 * SS)], fill=(239, 68, 68, 255), width=int(2.6 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=yellow),
    ))
    fh = make_hand(30, 142, 15, 122, lambda dr, px, py: dr.rectangle([px - 6 * SS, 14 * SS, px + 6 * SS, py], outline=yellow, width=int(2.6 * SS)))
    fm = make_hand(24, 190, 12, 170, lambda dr, px, py: dr.rectangle([px - 5 * SS, 10 * SS, px + 5 * SS, py], outline=steel, width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([48, 48, 418, 418], start=240, end=300, fill=(14, 38, 78, 255), width=6)
    pd.arc([48, 48, 418, 418], start=240, end=292, fill=yellow, width=6)
    pd.text((233, 324), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=yellow, anchor="mm")
    paste_rotated(prev, h_hand, 15, 122, 305)
    paste_rotated(prev, m_hand, 12, 170, 60)
    paste_rotated(prev, s_hand, 8, 178, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 20, steel)
        render_weekdays(fw / "Week", 72, 26, 18, yellow, steel)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 48, "y": 48, "w": 370, "h": 370, "start_angle": 240, "end_angle": 300, "fgcolor": "#FACC15", "bgcolor": "#0E264E", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 311, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 311, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 30, 142, 15, 122, 305),
        pointer_item("min", "Minutes_8888.png", 24, 190, 12, 170, 60),
        pointer_item("second", "Seconds_8888.png", 16, 218, 8, 178, 212),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 30, 142, 15, 122, 305), pointer_item("min", "Fade_Minutes_8888.png", 24, 190, 12, 170, 60)]
    return package_face("Krono_VaultDoor_01", "Krono Vault 33", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ── 4. Krono Power Armor (T-60 Amber & Cyan Helmet HUD) ───────────────────────

def build_power_armor() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    lum = 0.55 + 0.45 * np.exp(-r * r * 2.2)
    rgb[:, :, 0] = 28 * lum
    rgb[:, :, 1] = 24 * lum
    rgb[:, :, 2] = 18 * lum
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    amb = (245, 158, 11, 255)
    cyan = (56, 189, 248, 255)
    # Top compass strip
    d.line([(96 * SS, 76 * SS), (370 * SS, 76 * SS)], fill=(245, 158, 11, 130), width=int(2 * SS))
    f_c = ImageFont.truetype(FONT_MONO, 14 * SS)
    for lbl, cx in [("W", 122), ("NW", 174), ("N", 233), ("NE", 292), ("E", 344)]:
        d.text((cx * SS, 58 * SS), lbl, font=f_c, fill=amb if lbl == "N" else (245, 158, 11, 180), anchor="mm")
    d.polygon([(HC, 82 * SS), (HC - 6 * SS, 92 * SS), (HC + 6 * SS, 92 * SS)], fill=amb)
    d.text((HC, 206 * SS), ":", font=ImageFont.truetype(FONT_COMP_HEAVY, 90 * SS), fill=amb, anchor="mm")
    f_lb = ImageFont.truetype(FONT_MONO, 14 * SS)
    d.text((126 * SS, 344 * SS), "AP", font=f_lb, fill=amb, anchor="mm")
    d.text((233 * SS, 344 * SS), "CORE", font=f_lb, fill=cyan, anchor="mm")
    d.text((340 * SS, 344 * SS), "KCAL", font=f_lb, fill=amb, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([12, 12, 454, 454], start=132, end=228, fill=(44, 30, 10, 255), width=8)
    pd.arc([12, 12, 454, 454], start=158, end=228, fill=amb, width=8)
    pd.arc([12, 12, 454, 454], start=312, end=408, fill=(14, 36, 48, 255), width=8)
    pd.arc([12, 12, 454, 454], start=312, end=392, fill=cyan, width=8)
    pd.text((233, 124), "MON 21", font=ImageFont.truetype(FONT_MONO, 19), fill=amb, anchor="mm")
    fh = ImageFont.truetype(FONT_COMP_HEAVY, 90)
    pd.text((152, 210), "10", font=fh, fill=(255, 240, 200, 255), anchor="mm")
    pd.text((314, 210), "09", font=fh, fill=amb, anchor="mm")
    fv = ImageFont.truetype(FONT_MONO, 20)
    pd.text((126, 314), "6420", font=fv, fill=amb, anchor="mm")
    pd.text((233, 314), "88%", font=fv, fill=cyan, anchor="mm")
    pd.text((340, 314), "418", font=fv, fill=amb, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 58, 96, 90, (255, 240, 200, 255), font_path=FONT_COMP_HEAVY, include_pct=False)
        render_digits(fw / "Mn", "Mn", 58, 96, 90, amb, font_path=FONT_COMP_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 16, 24, 20, amb, font_path=FONT_MONO)
        render_weekdays(fw / "Week", 68, 24, 19, amb, cyan, font_path=FONT_MONO)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "step", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 132, "end_angle": 228, "fgcolor": "#F59E0B", "bgcolor": "#2C1E0A", "radius": 8, "arc_width": 8, "mode": 0},
        {"widget": "arc", "type": "battery", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 312, "end_angle": 408, "fgcolor": "#38BDF8", "bgcolor": "#0E2430", "radius": 8, "arc_width": 8, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 112, "w": 68, "h": 24, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 249, "y": 112, "w": 36, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 94, "y": 162, "w": 116, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 162, "w": 116, "h": 96, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 82, "y": 302, "w": 88, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 199, "y": 302, "w": 68, "h": 24, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 300, "y": 302, "w": 80, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 94, "y": 162, "w": 116, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 162, "w": 116, "h": 96, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_PowerArmor_01", "Krono Power Armor", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


# ── 5. Krono Nuka-Cola (Crimped Red Bottle Cap Analog) ────────────────────────

def build_nuka_cola() -> dict[str, Any]:
    _, _, r, theta = radial_coords()
    lum = 0.45 + 0.55 * np.exp(-r * r * 1.8) + 0.16 * np.cos(theta * 24.0) * (r > 0.85)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = np.clip(185 * lum, 0, 255)
    rgb[:, :, 1] = np.clip(26 * lum, 0, 255)
    rgb[:, :, 2] = np.clip(28 * lum, 0, 255)
    rgb[r > 0.992] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    cream = (254, 246, 224, 255)
    yellow = (250, 204, 21, 255)
    # 24 crimped metallic bottle cap scallops
    for i in range(24):
        a = math.radians(i * 15)
        cx, cy = HC + math.cos(a) * 218 * SS, HC + math.sin(a) * 218 * SS
        d.ellipse([cx - 10 * SS, cy - 10 * SS, cx + 10 * SS, cy + 10 * SS], outline=(254, 246, 224, 140), width=int(2.0 * SS))
    d.ellipse([HC - 0.88 * HC, HC - 0.88 * HC, HC + 0.88 * HC, HC + 0.88 * HC], outline=cream, width=int(2.6 * SS))
    f_num = ImageFont.truetype(FONT_SERIF_BOLD, 28 * SS)
    for hr in range(1, 13):
        a = math.radians(hr * 30 - 90)
        d.text((HC + math.cos(a) * 168 * SS, HC + math.sin(a) * 168 * SS), str(hr), font=f_num, fill=cream, anchor="mm")
    d.text((HC, 134 * SS), "NUKA-COLA", font=ImageFont.truetype(FONT_SERIF_BOLD, 20 * SS), fill=cream, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(28, 142, 14, 122, lambda dr, px, py: dr.polygon([(px, 12 * SS), (px - 8 * SS, 36 * SS), (px - 6 * SS, py + 12 * SS), (px + 6 * SS, py + 12 * SS), (px + 8 * SS, 36 * SS)], fill=cream, outline=(60, 8, 10, 255), width=int(2 * SS)))
    m_hand = make_hand(22, 190, 11, 170, lambda dr, px, py: dr.polygon([(px, 8 * SS), (px - 6 * SS, 30 * SS), (px - 5 * SS, py + 14 * SS), (px + 5 * SS, py + 14 * SS), (px + 6 * SS, 30 * SS)], fill=cream, outline=(60, 8, 10, 255), width=int(1.8 * SS)))
    s_hand = make_hand(16, 218, 8, 178, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 26 * SS)], fill=yellow, width=int(2.4 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=yellow),
    ))
    fh = make_hand(28, 142, 14, 122, lambda dr, px, py: dr.line([(px, 14 * SS), (px, py)], fill=cream, width=int(3.0 * SS)))
    fm = make_hand(22, 190, 11, 170, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=yellow, width=int(2.6 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([34, 34, 432, 432], start=242, end=298, fill=(90, 14, 16, 255), width=5)
    pd.arc([34, 34, 432, 432], start=242, end=290, fill=cream, width=5)
    pd.text((233, 318), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=cream, anchor="mm")
    paste_rotated(prev, h_hand, 14, 122, 305)
    paste_rotated(prev, m_hand, 11, 170, 60)
    paste_rotated(prev, s_hand, 8, 178, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 20, cream)
        render_weekdays(fw / "Week", 72, 26, 18, cream, yellow)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 34, "y": 34, "w": 398, "h": 398, "start_angle": 242, "end_angle": 298, "fgcolor": "#FEF6E0", "bgcolor": "#5A0E10", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 305, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 305, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 28, 142, 14, 122, 305),
        pointer_item("min", "Minutes_8888.png", 22, 190, 11, 170, 60),
        pointer_item("second", "Seconds_8888.png", 16, 218, 8, 178, 212),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 28, 142, 14, 122, 305), pointer_item("min", "Fade_Minutes_8888.png", 22, 190, 11, 170, 60)]
    return package_face("Krono_NukaCola_01", "Krono Nuka-Cola", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ── 6. Krono Vault-Tec (Corporate Blue & Yellow Retro-Futuristic) ─────────────

def build_vault_tec() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    lum = 0.45 + 0.55 * np.exp(-r * r * 1.9)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 14 * lum
    rgb[:, :, 1] = 56 * lum
    rgb[:, :, 2] = 122 * lum
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    yellow = (250, 204, 21, 255)
    white = (248, 250, 252, 255)
    # Procedural Vault-Tec winged-gear emblem at top
    d.line([(162 * SS, 72 * SS), (304 * SS, 72 * SS)], fill=yellow, width=int(4 * SS))
    d.line([(178 * SS, 82 * SS), (288 * SS, 82 * SS)], fill=yellow, width=int(3 * SS))
    d.ellipse([215 * SS, 54 * SS, 251 * SS, 90 * SS], fill=(10, 42, 92, 255), outline=yellow, width=int(4 * SS))
    d.ellipse([224 * SS, 63 * SS, 242 * SS, 81 * SS], fill=yellow)
    d.text((HC, 208 * SS), ":", font=ImageFont.truetype(FONT_HEAVY, 92 * SS), fill=yellow, anchor="mm")
    # Blue-glass dock at bottom
    d.rounded_rectangle([54 * SS, 294 * SS, 412 * SS, 378 * SS], radius=24 * SS, fill=(8, 32, 70, 255), outline=yellow, width=int(2.0 * SS))
    f_lb = ImageFont.truetype(FONT_BOLD, 14 * SS)
    d.text((116 * SS, 356 * SS), "BAT", font=f_lb, fill=yellow, anchor="mm")
    d.text((233 * SS, 356 * SS), "STEPS", font=f_lb, fill=yellow, anchor="mm")
    d.text((350 * SS, 356 * SS), "KCAL", font=f_lb, fill=yellow, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([10, 10, 456, 456], start=232, end=308, fill=(10, 32, 66, 255), width=7)
    pd.arc([10, 10, 456, 456], start=232, end=298, fill=yellow, width=7)
    pd.text((233, 120), "MON 21", font=ImageFont.truetype(FONT_BOLD, 20), fill=yellow, anchor="mm")
    fh = ImageFont.truetype(FONT_HEAVY, 92)
    pd.text((144, 212), "10", font=fh, fill=white, anchor="mm")
    pd.text((322, 212), "09", font=fh, fill=yellow, anchor="mm")
    fv = ImageFont.truetype(FONT_BOLD, 21)
    pd.text((116, 326), "88%", font=fv, fill=white, anchor="mm")
    pd.text((233, 326), "6420", font=fv, fill=white, anchor="mm")
    pd.text((350, 326), "418", font=fv, fill=white, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 66, 100, 92, white, font_path=FONT_HEAVY, include_pct=False)
        render_digits(fw / "Mn", "Mn", 66, 100, 92, yellow, font_path=FONT_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 17, 26, 21, white)
        render_weekdays(fw / "Week", 72, 26, 19, yellow, white)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 232, "end_angle": 308, "fgcolor": "#FACC15", "bgcolor": "#0A2042", "radius": 7, "arc_width": 7, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 107, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 107, "w": 38, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 78, "y": 162, "w": 132, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 162, "w": 132, "h": 100, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 80, "y": 313, "w": 72, "h": 26, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 187, "y": 313, "w": 92, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 304, "y": 313, "w": 92, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 78, "y": 162, "w": 132, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 162, "w": 132, "h": 100, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_VaultTec_01", "Krono Vault-Tec", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


# ── 7. Krono Pip-Boy Radar (Live 60s CRT Sonar Sweep Scope) ───────────────────

def build_pipboy_radar() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    scan = (np.sin(yy * 0.65) * 0.5 + 0.5) * 6.0
    glow = np.exp(-r * r * 1.9)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 2 + scan * 0.2
    rgb[:, :, 1] = 18 + scan * 1.6 + 18 * glow
    rgb[:, :, 2] = 7 + scan * 0.35
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    grn = (34, 255, 102, 248)
    ring_col = (34, 255, 102, 62)

    # 4 concentric sonar range rings + crosshairs
    for rad in (62, 114, 166, 214):
        d.ellipse([HC - rad * SS, HC - rad * SS, HC + rad * SS, HC + rad * SS], outline=ring_col, width=int(1.6 * SS))
    d.line([(20 * SS, HC), (446 * SS, HC)], fill=(34, 255, 102, 48), width=int(1.4 * SS))
    d.line([(HC, 20 * SS), (HC, 446 * SS)], fill=(34, 255, 102, 48), width=int(1.4 * SS))

    # Degree ticks around outer radar ring
    for deg in range(0, 360, 6):
        a = math.radians(deg - 90)
        ca, sa = math.cos(a), math.sin(a)
        r1 = (202 if deg % 30 == 0 else 208) * SS
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 214 * SS, HC + sa * 214 * SS)], fill=grn if deg % 90 == 0 else (34, 255, 102, 115), width=int((2.4 if deg % 30 == 0 else 1.2) * SS))

    # 3 glowing radar blips
    for bx, by in [(152, 128), (348, 174), (312, 312)]:
        d.ellipse([(bx - 10) * SS, (by - 10) * SS, (bx + 10) * SS, (by + 10) * SS], fill=(34, 255, 102, 60))
        d.ellipse([(bx - 4.5) * SS, (by - 4.5) * SS, (bx + 4.5) * SS, (by + 4.5) * SS], fill=(180, 255, 198, 255))

    # Real Vault Boy phosphor-green badge at top center
    paste_vault_boy_crt(img, 233, 98, 86)

    # Static colon on BG
    d.text((HC, 218 * SS), ":", font=ImageFont.truetype(FONT_MONO, 84 * SS), fill=grn, anchor="mm")
    f_lb = ImageFont.truetype(FONT_MONO, 14 * SS)
    d.text((126 * SS, 366 * SS), "HP", font=f_lb, fill=grn, anchor="mm")
    d.text((233 * SS, 366 * SS), "AP", font=f_lb, fill=grn, anchor="mm")
    d.text((340 * SS, 366 * SS), "RAD", font=f_lb, fill=grn, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    radar_hand = make_radar_sweep_hand((34, 255, 102), beam_len=210.0, peak_alpha=145, beam_alpha=245)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([8, 8, 458, 458], start=232, end=308, fill=(10, 42, 20, 255), width=6)
    pd.arc([8, 8, 458, 458], start=232, end=298, fill=grn, width=6)
    fh = ImageFont.truetype(FONT_MONO, 84)
    pd.text((148, 220), "10", font=fh, fill=grn, anchor="mm")
    pd.text((318, 220), "09", font=fh, fill=grn, anchor="mm")
    pd.text((233, 288), "MON 21", font=ImageFont.truetype(FONT_MONO, 20), fill=grn, anchor="mm")
    fv = ImageFont.truetype(FONT_MONO, 20)
    pd.text((126, 336), "88%", font=fv, fill=grn, anchor="mm")
    pd.text((233, 336), "6420", font=fv, fill=grn, anchor="mm")
    pd.text((340, 336), "418", font=fv, fill=grn, anchor="mm")
    paste_rotated(prev, radar_hand, 44, 214, 54)

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 60, 92, 84, grn, font_path=FONT_MONO, include_pct=False)
        render_digits(fw / "Sm", "Sm", 16, 24, 20, grn, font_path=FONT_MONO)
        render_weekdays(fw / "Week", 68, 24, 19, grn, grn, font_path=FONT_MONO)
        radar_hand.save(fw / "Seconds_8888.png")

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 8, "y": 8, "w": 450, "h": 450, "start_angle": 232, "end_angle": 308, "fgcolor": "#22FF66", "bgcolor": "#0A2A14", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "text", "type": "hour", "x": 88, "y": 174, "w": 120, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 174, "w": 120, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 175, "y": 276, "w": 68, "h": 24, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 249, "y": 276, "w": 36, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 92, "y": 324, "w": 68, "h": 24, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 189, "y": 324, "w": 88, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 300, "y": 324, "w": 80, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        pointer_item("second", "Seconds_8888.png", 48, 224, 44, 214, 54),
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 88, "y": 174, "w": 120, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 174, "w": 120, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_PipRadar_01", "Krono Pip-Boy Radar", 2, bg, prev, items, fade, ["Hr", "Sm", "Week"], ["Hr"], assets)


def main() -> None:
    print("Building 7 Fallout-inspired Krono watch faces...")
    results = [
        build_pipboy_green(),
        build_pipboy_amber(),
        build_vault_door(),
        build_power_armor(),
        build_nuka_cola(),
        build_vault_tec(),
        build_pipboy_radar(),
    ]

    cell = 260
    pad = 16
    sheet = Image.new("RGB", (cell * 3 + pad * 4, (cell + 32) * 2 + pad * 3), (10, 11, 14))
    draw = ImageDraw.Draw(sheet)
    lbl_font = ImageFont.truetype(FONT_BOLD, 14)
    for idx, res in enumerate(results):
        r_i, c_i = divmod(idx, 3)
        x = pad + c_i * (cell + pad)
        y = pad + r_i * (cell + 32 + pad)
        thumb = res["_preview"].resize((cell, cell), Image.Resampling.LANCZOS)
        sheet.paste(thumb, (x, y), thumb)
        draw.text((x + cell // 2, y + cell + 16), res["name"], font=lbl_font, fill=(226, 232, 240), anchor="mm")
    out_sheet = Path("/tmp/krono_fallout_6.png")
    sheet.save(out_sheet)
    print(f"Saved 2x3 contact sheet -> {out_sheet}")


if __name__ == "__main__":
    main()
