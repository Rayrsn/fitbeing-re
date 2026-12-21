#!/usr/bin/env python3
"""Procedural generator for 9 bespoke Krono custom watch faces.

Target: Zeblaze Btalk 3 GPS (466x466 round AMOLED, Actions ATS3085S / Creek OS).
Generates 4x supersampled assets into watchfaces/custom/<dial_name>/, packages
each into <dial_name>.zip + preview.png + watch-side preview_0565.bmp, and
renders a 3x3 contact sheet at /tmp/krono_9_preview_sheet.png.
"""

from __future__ import annotations

import json
import math
import random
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


def find_font(candidates: list[str]) -> str:
    for p in candidates:
        if Path(p).exists():
            return p
    raise FileNotFoundError(f"None of these fonts exist: {candidates}")


FONT_BOLD = find_font([
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
])
FONT_REG = find_font([
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
])
FONT_MONO = find_font([
    "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
    "/usr/share/fonts/liberation/LiberationMono-Bold.ttf",
    FONT_BOLD,
])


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
        draw = ImageDraw.Draw(img, "RGBA")
        draw.text((w * SS / 2, h * SS / 2), ch, font=font, fill=color, anchor="mm")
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
        draw = ImageDraw.Draw(img, "RGBA")
        draw.text((w * SS / 2, h * SS / 2), day, font=font, fill=weekend_color if idx >= 5 else color, anchor="mm")
        img.resize((w, h), Image.Resampling.LANCZOS).save(out_dir / f"Week_{idx}_8888.png")


def paste_rotated(
    base: Image.Image,
    hand: Image.Image,
    pivot_x: int,
    pivot_y: int,
    angle_deg: float,
) -> None:
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    canvas.paste(hand, (CENTER - pivot_x, CENTER - pivot_y), hand)
    rot = canvas.rotate(-angle_deg, resample=Image.Resampling.BICUBIC, center=(CENTER, CENTER))
    base.alpha_composite(rot)


def pointer_item(
    kind: str,
    pic: str,
    w: int,
    h: int,
    px: int,
    py: int,
    rotation: int,
) -> dict[str, Any]:
    return {
        "widget": "pointer",
        "type": kind,
        "x": CENTER - px,
        "y": CENTER - py,
        "w": SIZE,
        "h": SIZE,
        "picture": pic,
        "rotation": rotation,
        "centerx": px,
        "centery": py,
        "start_angle": 0,
        "end_angle": 360,
        "start_value": 0,
        "end_value": 360,
    }


def package_face(
    dial_name: str,
    display_name: str,
    dial_type: int,
    bg: Image.Image,
    preview_rgba: Image.Image,
    items: list[dict[str, Any]],
    fade_items: list[dict[str, Any]],
    folders: list[str],
    fade_folders: list[str],
    build_assets,
) -> dict[str, Any]:
    out_dir = CUSTOM_ROOT / dial_name
    if out_dir.exists():
        shutil.rmtree(out_dir)
    fw_dir = out_dir / "extracted" / "firmware"
    fw_dir.mkdir(parents=True, exist_ok=True)

    bg.convert("RGB").save(fw_dir / "BG_0565.bmp", format="BMP")
    build_assets(fw_dir)

    prev = circular_mask(preview_rgba)
    prev.save(out_dir / "preview.png")

    prev_rgb = Image.new("RGB", (SIZE, SIZE), (0, 0, 0))
    prev_rgb.paste(prev, (0, 0), prev)
    prev_rgb.resize((260, 260), Image.Resampling.LANCZOS).save(fw_dir / "preview_0565.bmp", format="BMP")

    dial_json = {
        "frame_version": 1,
        "dial_version": 1,
        "name": dial_name,
        "preview": "preview_0565.bmp",
        "dial_type": dial_type,
        "resolution_ratio": "466x466",
        "platform": "ats3085s",
        "size": 140,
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

    print(f"  Built {display_name:22s} -> {zip_path.name} ({zip_path.stat().st_size // 1024} KB)")
    return {
        "id": f"custom-{dial_name.lower().replace('_', '-')}",
        "name": display_name,
        "fileName": dial_name,
        "type": dial_type,
        "packageSize": max(40, zip_path.stat().st_size // 1024),
        "dialVersion": "1",
        "category": "custom",
        "folder": f"custom/{dial_name}",
        "zipFile": zip_path.name,
        "author": "Krono",
        "hasZip": True,
        "hasPreview": True,
        "zipBytes": zip_path.stat().st_size,
        "error": None,
        "_preview": prev,
    }


def make_hand(
    w: int,
    h: int,
    px: int,
    py: int,
    draw_fn,
) -> Image.Image:
    img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img, "RGBA")
    draw_fn(draw, px * SS, py * SS)
    return img.resize((w, h), Image.Resampling.LANCZOS)


# ── 1. Krono Bauhaus (Analog, Ivory Junghans/Braun Minimalism) ───────────────

def build_bauhaus() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    vign = np.clip(1.0 - r * r * 0.14, 0.80, 1.0)
    rgb[:, :, 0] = 244 * vign
    rgb[:, :, 1] = 240 * vign
    rgb[:, :, 2] = 232 * vign
    rgb[r > 0.99] = 18
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    d.ellipse([HC - 0.975 * HC, HC - 0.975 * HC, HC + 0.975 * HC, HC + 0.975 * HC], outline=(24, 24, 28, 255), width=4 * SS)
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        if i % 5 == 0:
            r1, r2, w = 0.78 * HC, 0.905 * HC, (4.2 if i % 15 == 0 else 2.8) * SS
            col = (234, 179, 8, 255) if i == 0 else (20, 20, 24, 255)
        else:
            r1, r2, w = 0.845 * HC, 0.905 * HC, 1.2 * SS
            col = (120, 118, 112, 220)
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * r2, HC + sa * r2)], fill=col, width=int(w))
    f_br = ImageFont.truetype(FONT_BOLD, 18 * SS)
    f_sm = ImageFont.truetype(FONT_REG, 14 * SS)
    d.text((HC, 130 * SS), "K R O N O", font=f_br, fill=(24, 24, 28, 245), anchor="mm")
    d.text((HC, 154 * SS), "BAUHAUS", font=f_sm, fill=(110, 108, 102, 230), anchor="mm")
    d.rounded_rectangle([190 * SS, 322 * SS, 276 * SS, 372 * SS], radius=8 * SS, fill=(232, 227, 217, 255), outline=(30, 30, 34, 180), width=int(1.4 * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(28, 146, 14, 126, lambda dr, px, py: (
        dr.rectangle([px - 5 * SS, 14 * SS, px + 5 * SS, py + 12 * SS], fill=(20, 20, 24, 255)),
        dr.ellipse([px - 8 * SS, py - 8 * SS, px + 8 * SS, py + 8 * SS], fill=(20, 20, 24, 255)),
    ))
    m_hand = make_hand(22, 198, 11, 178, lambda dr, px, py: (
        dr.rectangle([px - 3.5 * SS, 10 * SS, px + 3.5 * SS, py + 14 * SS], fill=(20, 20, 24, 255)),
        dr.ellipse([px - 6 * SS, py - 6 * SS, px + 6 * SS, py + 6 * SS], fill=(20, 20, 24, 255)),
    ))
    s_hand = make_hand(18, 232, 9, 192, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=(234, 179, 8, 255), width=int(2.6 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=(234, 179, 8, 255)),
        dr.ellipse([px - 2 * SS, py - 2 * SS, px + 2 * SS, py + 2 * SS], fill=(24, 24, 28, 255)),
    ))
    fh = make_hand(28, 146, 14, 126, lambda dr, px, py: dr.rectangle([px - 4 * SS, 16 * SS, px + 4 * SS, py], outline=(234, 179, 8, 220), width=int(2.2 * SS)))
    fm = make_hand(22, 198, 11, 178, lambda dr, px, py: dr.rectangle([px - 3 * SS, 12 * SS, px + 3 * SS, py], outline=(220, 220, 220, 200), width=int(2.0 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([24, 24, 442, 442], start=240, end=300, fill=(210, 204, 192, 255), width=4)
    pd.arc([24, 24, 442, 442], start=240, end=292, fill=(234, 179, 8, 255), width=4)
    fv = ImageFont.truetype(FONT_BOLD, 24)
    fs = ImageFont.truetype(FONT_BOLD, 19)
    pd.text((233, 347), "21", font=fv, fill=(24, 24, 28, 255), anchor="mm")
    pd.text((233, 295), "MON", font=fs, fill=(90, 88, 82, 255), anchor="mm")
    paste_rotated(prev, h_hand, 14, 126, 305)
    paste_rotated(prev, m_hand, 11, 178, 60)
    paste_rotated(prev, s_hand, 9, 192, 205)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 20, 30, 24, (24, 24, 28, 255))
        render_weekdays(fw / "Week", 76, 26, 19, (82, 80, 74, 255), (217, 119, 6, 255))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 24, "y": 24, "w": 418, "h": 418, "start_angle": 240, "end_angle": 300, "fgcolor": "#EAB308", "bgcolor": "#D2CCC0", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "text", "type": "day", "x": 209, "y": 332, "w": 48, "h": 30, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 195, "y": 282, "w": 76, "h": 26, "count": 7, "array_img": "Week"},
        pointer_item("hour", "Hours_8888.png", 28, 146, 14, 126, 305),
        pointer_item("min", "Minutes_8888.png", 22, 198, 11, 178, 60),
        pointer_item("second", "Seconds_8888.png", 18, 232, 9, 192, 205),
    ]
    fade = [
        pointer_item("hour", "Fade_Hours_8888.png", 28, 146, 14, 126, 305),
        pointer_item("min", "Fade_Minutes_8888.png", 22, 198, 11, 178, 60),
    ]
    return package_face("Krono_Bauhaus_01", "Krono Bauhaus", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ── 2. Krono Cyber HUD (Digital, Tactical Fighter-Jet Cyan HUD) ──────────────

def build_cyberhud() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    scan = (np.sin(yy * 0.55) * 0.5 + 0.5) * 3.0
    rgb[:, :, 0] = 3 + scan * 0.3
    rgb[:, :, 1] = 8 + scan * 0.9 + 8 * np.exp(-r * r * 3.2)
    rgb[:, :, 2] = 15 + scan * 1.4 + 14 * np.exp(-r * r * 3.0)
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    cyan = (34, 211, 238, 235)
    dim = (34, 211, 238, 70)
    d.ellipse([HC - 0.96 * HC, HC - 0.96 * HC, HC + 0.96 * HC, HC + 0.96 * HC], outline=dim, width=2 * SS)
    # Angular targeting brackets around time
    for sx, sy in [(-1, -1), (1, -1), (-1, 1), (1, 1)]:
        bx = HC + sx * 172 * SS
        by = HC + sy * 64 * SS
        d.line([(bx, by), (bx - sx * 24 * SS, by)], fill=cyan, width=int(2.4 * SS))
        d.line([(bx, by), (bx, by - sy * 20 * SS)], fill=cyan, width=int(2.4 * SS))
    # Subtle horizontal crosshair ticks
    for x1, x2 in [(34, 54), (412, 432)]:
        d.line([(x1 * SS, HC), (x2 * SS, HC)], fill=cyan, width=int(2.0 * SS))
    # Static glowing colon on background so it renders on the live watch too
    f_col = ImageFont.truetype(FONT_MONO, 90 * SS)
    d.text((HC, 230 * SS), ":", font=f_col, fill=(34, 211, 238, 185), anchor="mm")
    f_hdr = ImageFont.truetype(FONT_MONO, 14 * SS)
    f_tac = ImageFont.truetype(FONT_MONO, 13 * SS)
    f_lb = ImageFont.truetype(FONT_MONO, 15 * SS)
    d.text((HC, 66 * SS), "SYS // HUD-01", font=f_hdr, fill=(34, 211, 238, 210), anchor="mm")
    d.text((122 * SS, 356 * SS), "STEPS", font=f_lb, fill=(56, 189, 248, 220), anchor="mm")
    d.text((233 * SS, 356 * SS), "BAT", font=f_lb, fill=(52, 211, 153, 220), anchor="mm")
    d.text((344 * SS, 356 * SS), "KCAL", font=f_lb, fill=(251, 146, 60, 220), anchor="mm")
    d.text((HC, 114 * SS), "KRONO :: TACTICAL", font=f_tac, fill=(148, 163, 184, 210), anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([12, 12, 454, 454], start=135, end=225, fill=(14, 38, 48, 255), width=6)
    pd.arc([12, 12, 454, 454], start=158, end=225, fill=(56, 189, 248, 255), width=6)
    pd.arc([12, 12, 454, 454], start=315, end=405, fill=(48, 26, 14, 255), width=6)
    pd.arc([12, 12, 454, 454], start=315, end=378, fill=(251, 146, 60, 255), width=6)
    pd.arc([12, 12, 454, 454], start=235, end=305, fill=(16, 42, 34, 255), width=6)
    pd.arc([12, 12, 454, 454], start=235, end=295, fill=(52, 211, 153, 255), width=6)
    fh = ImageFont.truetype(FONT_MONO, 90)
    fd = ImageFont.truetype(FONT_MONO, 20)
    fs = ImageFont.truetype(FONT_MONO, 22)
    pd.text((138, 233), "10", font=fh, fill=(34, 211, 238, 255), anchor="mm")
    pd.text((328, 233), "09", font=fh, fill=(241, 245, 249, 255), anchor="mm")
    pd.text((233, 148), "MON 21", font=fd, fill=(226, 232, 240, 235), anchor="mm")
    pd.text((122, 324), "6420", font=fs, fill=(241, 245, 249, 255), anchor="mm")
    pd.text((233, 324), "88%", font=fs, fill=(52, 211, 153, 255), anchor="mm")
    pd.text((344, 324), "418", font=fs, fill=(241, 245, 249, 255), anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 68, 100, 90, (34, 211, 238, 255), font_path=FONT_MONO, include_pct=False)
        render_digits(fw / "Mn", "Mn", 68, 100, 90, (241, 245, 249, 255), font_path=FONT_MONO, include_pct=False)
        render_digits(fw / "Sm", "Sm", 18, 28, 22, (226, 232, 240, 255), font_path=FONT_MONO)
        render_weekdays(fw / "Week", 72, 26, 19, (34, 211, 238, 240), (251, 146, 60, 255), font_path=FONT_MONO)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "step", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 135, "end_angle": 225, "fgcolor": "#38BDF8", "bgcolor": "#0E2630", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "arc", "type": "calorie", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 315, "end_angle": 405, "fgcolor": "#FB923C", "bgcolor": "#301A0E", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "arc", "type": "battery", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 235, "end_angle": 305, "fgcolor": "#34D399", "bgcolor": "#102A22", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "text", "type": "hour", "x": 70, "y": 183, "w": 136, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 260, "y": 183, "w": 136, "h": 100, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 172, "y": 135, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 248, "y": 134, "w": 42, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 74, "y": 310, "w": 96, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 195, "y": 310, "w": 76, "h": 28, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 296, "y": 310, "w": 96, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 70, "y": 183, "w": 136, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 260, "y": 183, "w": 136, "h": 100, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_CyberHUD_01", "Krono Cyber HUD", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


# ── 3. Krono Solaris (Analog, Midnight Sapphire & 18k Rose Gold) ──────────────

def build_solaris() -> dict[str, Any]:
    _, yy, r, theta = radial_coords()
    sun = 0.5 + 0.5 * np.cos(2.0 * theta - 0.7)
    lum = 0.35 + 0.65 * np.exp(-r * r * 1.9) + 0.25 * sun * (1.0 - np.clip(r, 0, 1))
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 10 * lum
    rgb[:, :, 1] = 24 * lum
    rgb[:, :, 2] = 62 * lum
    # Brushed rose-gold bezel
    bez = (r >= 0.925) & (r <= 0.992)
    sh = 0.55 + 0.45 * np.cos(2.0 * theta + 0.6)
    rgb[bez, 0] = 216 * sh[bez]
    rgb[bez, 1] = 158 * sh[bez]
    rgb[bez, 2] = 128 * sh[bez]
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    gold = (224, 172, 140, 255)
    d.ellipse([HC - 0.925 * HC, HC - 0.925 * HC, HC + 0.925 * HC, HC + 0.925 * HC], outline=gold, width=int(2.2 * SS))
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        if i % 5 == 0:
            r1, r2 = 0.75 * HC, 0.89 * HC
            d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * r2, HC + sa * r2)], fill=gold, width=int((6.2 if i % 15 == 0 else 4.2) * SS))
        else:
            r1, r2 = 0.855 * HC, 0.89 * HC
            d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * r2, HC + sa * r2)], fill=(224, 172, 140, 120), width=int(1.2 * SS))
    f_b = ImageFont.truetype(FONT_BOLD, 19 * SS)
    f_s = ImageFont.truetype(FONT_REG, 13 * SS)
    f_st = ImageFont.truetype(FONT_BOLD, 13 * SS)
    d.text((HC, 130 * SS), "K R O N O", font=f_b, fill=gold, anchor="mm")
    d.text((HC, 154 * SS), "SOLARIS · GENEVE", font=f_s, fill=(245, 224, 206, 200), anchor="mm")
    d.ellipse([177 * SS, 284 * SS, 289 * SS, 396 * SS], fill=(8, 16, 40, 210), outline=(224, 172, 140, 160), width=int(1.4 * SS))
    d.text((HC, 364 * SS), "STEPS", font=f_st, fill=(224, 172, 140, 215), anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(32, 150, 16, 130, lambda dr, px, py: (
        dr.polygon([(px, 12 * SS), (px - 10 * SS, py - 10 * SS), (px, py + 14 * SS), (px + 10 * SS, py - 10 * SS)], fill=(232, 182, 150, 255)),
        dr.polygon([(px, 12 * SS), (px, py + 14 * SS), (px + 10 * SS, py - 10 * SS)], fill=(176, 122, 92, 255)),
    ))
    m_hand = make_hand(26, 202, 13, 182, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 8 * SS, py - 12 * SS), (px, py + 16 * SS), (px + 8 * SS, py - 12 * SS)], fill=(242, 198, 168, 255)),
        dr.polygon([(px, 8 * SS), (px, py + 16 * SS), (px + 8 * SS, py - 12 * SS)], fill=(182, 128, 98, 255)),
    ))
    s_hand = make_hand(18, 234, 9, 194, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=(252, 232, 212, 255), width=int(2.2 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=(224, 172, 140, 255)),
    ))
    fh = make_hand(32, 150, 16, 130, lambda dr, px, py: dr.polygon([(px, 14 * SS), (px - 8 * SS, py - 10 * SS), (px, py + 4 * SS), (px + 8 * SS, py - 10 * SS)], outline=(224, 172, 140, 210), width=int(2.4 * SS)))
    fm = make_hand(26, 202, 13, 182, lambda dr, px, py: dr.polygon([(px, 10 * SS), (px - 6 * SS, py - 12 * SS), (px, py + 4 * SS), (px + 6 * SS, py - 12 * SS)], outline=(224, 172, 140, 210), width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([177, 284, 289, 396], start=135, end=405, fill=(40, 32, 58, 255), width=5)
    pd.arc([177, 284, 289, 396], start=135, end=330, fill=(224, 172, 140, 255), width=5)
    pd.arc([20, 20, 446, 446], start=238, end=302, fill=(32, 40, 74, 255), width=4)
    pd.arc([20, 20, 446, 446], start=238, end=294, fill=(224, 172, 140, 255), width=4)
    fv = ImageFont.truetype(FONT_BOLD, 21)
    pd.text((233, 335), "6420", font=fv, fill=(248, 232, 216, 255), anchor="mm")
    pd.text((336, 233), "MON 21", font=ImageFont.truetype(FONT_BOLD, 18), fill=(245, 224, 206, 235), anchor="mm")
    paste_rotated(prev, h_hand, 16, 130, 305)
    paste_rotated(prev, m_hand, 13, 182, 60)
    paste_rotated(prev, s_hand, 9, 194, 216)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 21, (248, 232, 216, 255))
        render_weekdays(fw / "Week", 68, 24, 17, (224, 172, 140, 240), (251, 146, 60, 255))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 20, "y": 20, "w": 426, "h": 426, "start_angle": 238, "end_angle": 302, "fgcolor": "#E0AC8C", "bgcolor": "#20284A", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "arc", "type": "step", "x": 177, "y": 284, "w": 112, "h": 112, "start_angle": 135, "end_angle": 405, "fgcolor": "#E0AC8C", "bgcolor": "#28203A", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "text", "type": "step", "x": 185, "y": 322, "w": 96, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 282, "y": 221, "w": 68, "h": 24, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 352, "y": 220, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 32, 150, 16, 130, 305),
        pointer_item("min", "Minutes_8888.png", 26, 202, 13, 182, 60),
        pointer_item("second", "Seconds_8888.png", 18, 234, 9, 194, 216),
    ]
    fade = [
        pointer_item("hour", "Fade_Hours_8888.png", 32, 150, 16, 130, 305),
        pointer_item("min", "Fade_Minutes_8888.png", 26, 202, 13, 182, 60),
    ]
    return package_face("Krono_Solaris_01", "Krono Solaris", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ── 4. Krono Field Tactical (Analog Flieger Pilot Watch) ─────────────────────

def build_fieldtac() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    base = 1.0 - np.clip(r * 0.25, 0, 0.25)
    rgb[:, :, 0] = 20 * base
    rgb[:, :, 1] = 25 * base
    rgb[:, :, 2] = 20 * base
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    lume = (218, 224, 178, 255)
    olive = (116, 132, 102, 220)
    d.ellipse([HC - 0.96 * HC, HC - 0.96 * HC, HC + 0.96 * HC, HC + 0.96 * HC], outline=olive, width=2 * SS)
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        r1 = (0.83 if i % 5 == 0 else 0.87) * HC
        r2 = 0.92 * HC
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * r2, HC + sa * r2)], fill=lume if i % 5 == 0 else olive, width=int((3.2 if i % 5 == 0 else 1.4) * SS))
    # Iconic Flieger 12 o'clock triangle + two dots
    d.polygon([(HC, 30 * SS), (HC - 14 * SS, 54 * SS), (HC + 14 * SS, 54 * SS)], fill=lume)
    d.ellipse([HC - 26 * SS, 38 * SS, HC - 18 * SS, 46 * SS], fill=lume)
    d.ellipse([HC + 18 * SS, 38 * SS, HC + 26 * SS, 46 * SS], fill=lume)
    f_num = ImageFont.truetype(FONT_BOLD, 26 * SS)
    f_24 = ImageFont.truetype(FONT_BOLD, 14 * SS)
    for hr in range(1, 12):
        a = math.radians(hr * 30 - 90)
        d.text((HC + math.cos(a) * 158 * SS, HC + math.sin(a) * 158 * SS), str(hr), font=f_num, fill=lume, anchor="mm")
        d.text((HC + math.cos(a) * 112 * SS, HC + math.sin(a) * 112 * SS), str(hr + 12), font=f_24, fill=(142, 160, 126, 235), anchor="mm")
    d.text((HC, 158 * SS), "FLIEGER · GPS", font=ImageFont.truetype(FONT_BOLD, 14 * SS), fill=(217, 119, 6, 235), anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(30, 148, 15, 128, lambda dr, px, py: (
        dr.polygon([(px, 28 * SS), (px - 10 * SS, 52 * SS), (px - 10 * SS, py + 12 * SS), (px + 10 * SS, py + 12 * SS), (px + 10 * SS, 52 * SS)], fill=(218, 224, 178, 255), outline=(30, 36, 30, 255)),
        dr.line([(px, 12 * SS), (px, 30 * SS)], fill=(218, 224, 178, 255), width=int(3.0 * SS)),
    ))
    m_hand = make_hand(24, 200, 12, 180, lambda dr, px, py: (
        dr.polygon([(px, 24 * SS), (px - 7 * SS, 48 * SS), (px - 7 * SS, py + 14 * SS), (px + 7 * SS, py + 14 * SS), (px + 7 * SS, 48 * SS)], fill=(238, 242, 205, 255), outline=(30, 36, 30, 255)),
        dr.line([(px, 8 * SS), (px, 26 * SS)], fill=(238, 242, 205, 255), width=int(2.4 * SS)),
    ))
    s_hand = make_hand(18, 232, 9, 192, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=(245, 158, 11, 255), width=int(2.4 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=(245, 158, 11, 255)),
    ))
    fh = make_hand(30, 148, 15, 128, lambda dr, px, py: dr.rectangle([px - 6 * SS, 28 * SS, px + 6 * SS, py], outline=(218, 224, 178, 210), width=int(2.4 * SS)))
    fm = make_hand(24, 200, 12, 180, lambda dr, px, py: dr.rectangle([px - 5 * SS, 22 * SS, px + 5 * SS, py], outline=(218, 224, 178, 210), width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([8, 8, 458, 458], start=135, end=225, fill=(36, 44, 34, 255), width=5)
    pd.arc([8, 8, 458, 458], start=158, end=225, fill=(218, 224, 178, 255), width=5)
    pd.arc([8, 8, 458, 458], start=315, end=405, fill=(44, 34, 18, 255), width=5)
    pd.arc([8, 8, 458, 458], start=315, end=380, fill=(245, 158, 11, 255), width=5)
    pd.text((233, 302), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=lume, anchor="mm")
    paste_rotated(prev, h_hand, 15, 128, 305)
    paste_rotated(prev, m_hand, 12, 180, 60)
    paste_rotated(prev, s_hand, 9, 192, 210)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 21, lume)
        render_weekdays(fw / "Week", 74, 26, 19, lume, (245, 158, 11, 255))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "step", "x": 8, "y": 8, "w": 450, "h": 450, "start_angle": 135, "end_angle": 225, "fgcolor": "#DAE0B2", "bgcolor": "#242C22", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "arc", "type": "battery", "x": 8, "y": 8, "w": 450, "h": 450, "start_angle": 315, "end_angle": 405, "fgcolor": "#F59E0B", "bgcolor": "#2C2212", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "array", "type": "week", "x": 174, "y": 289, "w": 74, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 252, "y": 289, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 30, 148, 15, 128, 305),
        pointer_item("min", "Minutes_8888.png", 24, 200, 12, 180, 60),
        pointer_item("second", "Seconds_8888.png", 18, 232, 9, 192, 210),
    ]
    fade = [
        pointer_item("hour", "Fade_Hours_8888.png", 30, 148, 15, 128, 305),
        pointer_item("min", "Fade_Minutes_8888.png", 24, 200, 12, 180, 60),
    ]
    return package_face("Krono_FieldTac_01", "Krono Field Tactical", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ── 5. Krono Neon Pulse (Digital Synthwave Outrun Grid) ───────────────────────

def build_neonpulse() -> dict[str, Any]:
    xx, yy, r, _ = radial_coords()
    t = np.clip(yy / HI, 0, 1)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    # Deep violet-obsidian sky fading into magenta horizon
    glow = np.exp(-((t - 0.62) ** 2) * 28.0)
    rgb[:, :, 0] = 10 + 46 * glow
    rgb[:, :, 1] = 6 + 10 * glow
    rgb[:, :, 2] = 28 + 38 * glow
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    # Perspective synthwave horizon grid
    hy = int(0.62 * HI)
    d.line([(0, hy), (HI, hy)], fill=(244, 63, 94, 210), width=int(2.2 * SS))
    for k in range(1, 8):
        y = hy + int((k ** 1.65) * 14 * SS)
        if y < HI:
            d.line([(0, y), (HI, y)], fill=(244, 63, 94, 95), width=int(1.2 * SS))
    for i in range(-6, 7):
        d.line([(HC + i * 28 * SS, hy), (HC + i * 115 * SS, HI)], fill=(6, 182, 212, 90), width=int(1.2 * SS))
    d.text((HC, 74 * SS), "OUTRUN // 86", font=ImageFont.truetype(FONT_BOLD, 15 * SS), fill=(244, 63, 94, 225), anchor="mm")
    # Static yellow colon on background so it renders on the live watch too
    d.text((HC, 206 * SS), ":", font=ImageFont.truetype(FONT_BOLD, 96 * SS), fill=(250, 204, 21, 225), anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([12, 12, 454, 454], start=130, end=230, fill=(46, 12, 32, 255), width=7)
    pd.arc([12, 12, 454, 454], start=156, end=230, fill=(244, 63, 94, 255), width=7)
    pd.arc([12, 12, 454, 454], start=310, end=410, fill=(10, 38, 46, 255), width=7)
    pd.arc([12, 12, 454, 454], start=310, end=378, fill=(6, 182, 212, 255), width=7)
    fh = ImageFont.truetype(FONT_BOLD, 96)
    pd.text((140, 211), "10", font=fh, fill=(244, 63, 94, 255), anchor="mm")
    pd.text((326, 211), "09", font=fh, fill=(6, 182, 212, 255), anchor="mm")
    pd.text((233, 128), "MON 21", font=ImageFont.truetype(FONT_BOLD, 22), fill=(250, 204, 21, 255), anchor="mm")
    pd.text((148, 339), "6420", font=ImageFont.truetype(FONT_BOLD, 24), fill=(244, 63, 94, 255), anchor="mm")
    pd.text((318, 339), "418", font=ImageFont.truetype(FONT_BOLD, 24), fill=(6, 182, 212, 255), anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 72, 106, 96, (244, 63, 94, 255), include_pct=False)
        render_digits(fw / "Mn", "Mn", 72, 106, 96, (6, 182, 212, 255), include_pct=False)
        render_digits(fw / "Sm", "Sm", 20, 30, 24, (250, 204, 21, 255))
        render_weekdays(fw / "Week", 78, 28, 20, (250, 204, 21, 255), (244, 63, 94, 255))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "step", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 130, "end_angle": 230, "fgcolor": "#F43F5E", "bgcolor": "#2E0C20", "radius": 7, "arc_width": 7, "mode": 0},
        {"widget": "arc", "type": "calorie", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 310, "end_angle": 410, "fgcolor": "#06B6D4", "bgcolor": "#0A262E", "radius": 7, "arc_width": 7, "mode": 0},
        {"widget": "text", "type": "hour", "x": 68, "y": 158, "w": 144, "h": 106, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 254, "y": 158, "w": 144, "h": 106, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 170, "y": 114, "w": 78, "h": 28, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 252, "y": 113, "w": 44, "h": 30, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 96, "y": 324, "w": 104, "h": 30, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 266, "y": 324, "w": 104, "h": 30, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 68, "y": 158, "w": 144, "h": 106, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 254, "y": 158, "w": 144, "h": 106, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_NeonPulse_01", "Krono Neon Pulse", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


# ── 6. Krono Monolith (Brutalist Swiss Stacked Typography) ────────────────────

def build_monolith() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 8.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    # Vermilion Swiss accent bar separating stacked hour & minute
    d.rectangle([136 * SS, 229 * SS, 330 * SS, 237 * SS], fill=(239, 68, 68, 255))
    d.text((HC, 48 * SS), "M O N O L I T H", font=ImageFont.truetype(FONT_BOLD, 15 * SS), fill=(148, 163, 184, 215), anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([10, 10, 456, 456], start=0, end=360, fill=(28, 30, 36, 255), width=4)
    pd.arc([10, 10, 456, 456], start=-90, end=218, fill=(248, 250, 252, 255), width=4)
    fh = ImageFont.truetype(FONT_BOLD, 130)
    pd.text((233, 148), "10", font=fh, fill=(248, 250, 252, 255), anchor="mm")
    pd.text((233, 318), "09", font=fh, fill=(148, 163, 184, 255), anchor="mm")
    pd.text((86, 233), "MON", font=ImageFont.truetype(FONT_BOLD, 19), fill=(239, 68, 68, 255), anchor="mm")
    pd.text((366, 233), "21", font=ImageFont.truetype(FONT_BOLD, 22), fill=(248, 250, 252, 255), anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 88, 120, 112, (248, 250, 252, 255), include_pct=False)
        render_digits(fw / "Mn", "Mn", 88, 120, 112, (148, 163, 184, 255), include_pct=False)
        render_digits(fw / "Sm", "Sm", 20, 28, 22, (248, 250, 252, 255))
        render_weekdays(fw / "Week", 76, 26, 19, (239, 68, 68, 255), (248, 250, 252, 255))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 0, "end_angle": 360, "fgcolor": "#F8FAFC", "bgcolor": "#1C1E24", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "text", "type": "hour", "x": 141, "y": 88, "w": 184, "h": 120, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 141, "y": 258, "w": 184, "h": 120, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 48, "y": 220, "w": 76, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 344, "y": 219, "w": 44, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 141, "y": 88, "w": 184, "h": 120, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 141, "y": 258, "w": 184, "h": 120, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_Monolith_01", "Krono Monolith", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


# ── 7. Krono Abyss 300 (Deep-Sea Diver Watch) ─────────────────────────────────

def build_abyss300() -> dict[str, Any]:
    _, _, r, theta = radial_coords()
    lum = np.exp(-r * r * 2.2)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 4 + 6 * lum
    rgb[:, :, 1] = 20 + 26 * lum
    rgb[:, :, 2] = 28 + 34 * lum
    # Matte ceramic dive bezel
    bez = (r >= 0.84) & (r <= 0.992)
    rgb[bez, 0] = 10
    rgb[bez, 1] = 28
    rgb[bez, 2] = 36
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    lume = (94, 234, 212, 255)
    orange = (249, 115, 22, 255)
    f_bez = ImageFont.truetype(FONT_BOLD, 20 * SS)
    # Dive bezel numbers 15, 30, 45 + pearl at 12
    d.polygon([(HC, 42 * SS), (HC - 11 * SS, 20 * SS), (HC + 11 * SS, 20 * SS)], fill=lume)
    d.ellipse([HC - 4 * SS, 24 * SS, HC + 4 * SS, 32 * SS], fill=(255, 255, 255, 255))
    for num, deg in [(15, 0), (30, 90), (45, 180)]:
        a = math.radians(deg)
        d.text((HC + math.cos(a) * 213 * SS, HC + math.sin(a) * 213 * SS), str(num), font=f_bez, fill=(226, 232, 240, 235), anchor="mm")
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        if i % 5 == 0 and i != 0 and i != 15 and i != 30 and i != 45:
            d.line([(HC + ca * 206 * SS, HC + sa * 206 * SS), (HC + ca * 222 * SS, HC + sa * 222 * SS)], fill=(226, 232, 240, 190), width=int(2.6 * SS))
        elif i % 5 != 0 and i <= 20:
            d.line([(HC + ca * 212 * SS, HC + sa * 212 * SS), (HC + ca * 222 * SS, HC + sa * 222 * SS)], fill=orange, width=int(1.6 * SS))
    # Diver circular indices
    for hr in range(12):
        a = math.radians(hr * 30 - 90)
        ix, iy = HC + math.cos(a) * 168 * SS, HC + math.sin(a) * 168 * SS
        if hr == 0:
            d.polygon([(HC, iy + 14 * SS), (HC - 13 * SS, iy - 12 * SS), (HC + 13 * SS, iy - 12 * SS)], fill=lume, outline=(255, 255, 255, 240))
        elif hr in (3, 6, 9):
            w, h = (26, 12) if hr in (3, 9) else (12, 26)
            d.rounded_rectangle([ix - w / 2 * SS, iy - h / 2 * SS, ix + w / 2 * SS, iy + h / 2 * SS], radius=3 * SS, fill=lume, outline=(255, 255, 255, 230))
        else:
            rad = 9 * SS
            d.ellipse([ix - rad, iy - rad, ix + rad, iy + rad], fill=lume, outline=(255, 255, 255, 230), width=int(1.8 * SS))
    d.text((HC, 130 * SS), "ABYSS 300M", font=ImageFont.truetype(FONT_BOLD, 18 * SS), fill=(226, 232, 240, 235), anchor="mm")
    d.text((HC, 154 * SS), "PRO DIVER", font=ImageFont.truetype(FONT_BOLD, 13 * SS), fill=orange, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(38, 150, 19, 130, lambda dr, px, py: (
        dr.polygon([(px, 14 * SS), (px - 11 * SS, 36 * SS), (px - 8 * SS, py + 12 * SS), (px + 8 * SS, py + 12 * SS), (px + 11 * SS, 36 * SS)], fill=(230, 238, 244, 255)),
        dr.ellipse([px - 13 * SS, 42 * SS, px + 13 * SS, 68 * SS], fill=lume, outline=(230, 238, 244, 255), width=int(2.2 * SS)),
    ))
    m_hand = make_hand(30, 200, 15, 180, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 9 * SS, 32 * SS), (px - 7 * SS, py + 14 * SS), (px + 7 * SS, py + 14 * SS), (px + 9 * SS, 32 * SS)], fill=orange),
        dr.rectangle([px - 3 * SS, 38 * SS, px + 3 * SS, py - 24 * SS], fill=(255, 247, 237, 255)),
    ))
    s_hand = make_hand(20, 228, 10, 188, lambda dr, px, py: (
        dr.line([(px, 12 * SS), (px, py + 28 * SS)], fill=lume, width=int(2.4 * SS)),
        dr.ellipse([px - 7 * SS, 40 * SS, px + 7 * SS, 54 * SS], fill=lume, outline=orange, width=int(2.0 * SS)),
        dr.ellipse([px - 6 * SS, py - 6 * SS, px + 6 * SS, py + 6 * SS], fill=(230, 238, 244, 255)),
    ))
    fh = make_hand(38, 150, 19, 130, lambda dr, px, py: dr.ellipse([px - 11 * SS, 42 * SS, px + 11 * SS, 64 * SS], outline=lume, width=int(2.6 * SS)))
    fm = make_hand(30, 200, 15, 180, lambda dr, px, py: dr.rectangle([px - 4 * SS, 14 * SS, px + 4 * SS, py], outline=orange, width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([44, 44, 422, 422], start=242, end=298, fill=(14, 42, 48, 255), width=4)
    pd.arc([44, 44, 422, 422], start=242, end=290, fill=lume, width=4)
    pd.text((233, 320), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=lume, anchor="mm")
    paste_rotated(prev, h_hand, 19, 130, 305)
    paste_rotated(prev, m_hand, 15, 180, 60)
    paste_rotated(prev, s_hand, 10, 188, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 21, lume)
        render_weekdays(fw / "Week", 74, 26, 19, lume, orange)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 44, "y": 44, "w": 378, "h": 378, "start_angle": 242, "end_angle": 298, "fgcolor": "#5EEAD4", "bgcolor": "#0E2A30", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "array", "type": "week", "x": 174, "y": 307, "w": 74, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 252, "y": 307, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 38, 150, 19, 130, 305),
        pointer_item("min", "Minutes_8888.png", 30, 200, 15, 180, 60),
        pointer_item("second", "Seconds_8888.png", 20, 228, 10, 188, 212),
    ]
    fade = [
        pointer_item("hour", "Fade_Hours_8888.png", 38, 150, 19, 130, 305),
        pointer_item("min", "Fade_Minutes_8888.png", 30, 200, 15, 180, 60),
    ]
    return package_face("Krono_Abyss300_01", "Krono Abyss 300", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ── 8. Krono Terminal (Retro CRT Phosphor-Green Hacker Terminal) ──────────────

def build_terminal() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    scan = (np.sin(yy * 0.7) * 0.5 + 0.5) * 4.5
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 2 + scan * 0.2
    rgb[:, :, 1] = 10 + scan * 1.1 + 8 * np.exp(-r * r * 2.5)
    rgb[:, :, 2] = 4 + scan * 0.3
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    grn = (74, 222, 128, 235)
    dim = (74, 222, 128, 70)
    d.ellipse([HC - 0.96 * HC, HC - 0.96 * HC, HC + 0.96 * HC, HC + 0.96 * HC], outline=dim, width=2 * SS)
    f_hdr = ImageFont.truetype(FONT_MONO, 16 * SS)
    f_lbl = ImageFont.truetype(FONT_MONO, 18 * SS)
    f_col = ImageFont.truetype(FONT_MONO, 96 * SS)
    d.text((HC, 76 * SS), "root@krono:~$ now", font=f_hdr, fill=(74, 222, 128, 210), anchor="mm")
    d.line([(68 * SS, 108 * SS), (398 * SS, 108 * SS)], fill=dim, width=int(1.6 * SS))
    # Static glowing colon on background so it renders on the live watch too
    d.text((HC, 188 * SS), ":", font=f_col, fill=(74, 222, 128, 175), anchor="mm")
    d.line([(68 * SS, 274 * SS), (398 * SS, 274 * SS)], fill=dim, width=int(1.6 * SS))
    d.text((122 * SS, 308 * SS), "BAT:", font=f_lbl, fill=(74, 222, 128, 190), anchor="rm")
    d.text((122 * SS, 348 * SS), "STP:", font=f_lbl, fill=(74, 222, 128, 190), anchor="rm")
    d.text((290 * SS, 308 * SS), "CAL:", font=f_lbl, fill=(74, 222, 128, 190), anchor="rm")
    d.text((290 * SS, 348 * SS), "DAY:", font=f_lbl, fill=(74, 222, 128, 190), anchor="rm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([12, 12, 454, 454], start=232, end=308, fill=(14, 44, 24, 255), width=5)
    pd.arc([12, 12, 454, 454], start=232, end=298, fill=grn, width=5)
    fh = ImageFont.truetype(FONT_MONO, 96)
    pd.text((136, 191), "10", font=fh, fill=grn, anchor="mm")
    pd.text((330, 191), "09", font=fh, fill=grn, anchor="mm")
    fs = ImageFont.truetype(FONT_MONO, 22)
    pd.text((130, 308), "88%", font=fs, fill=grn, anchor="lm")
    pd.text((130, 348), "6420", font=fs, fill=grn, anchor="lm")
    pd.text((298, 308), "418", font=fs, fill=grn, anchor="lm")
    pd.text((298, 348), "21", font=fs, fill=grn, anchor="lm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 72, 106, 96, (74, 222, 128, 255), font_path=FONT_MONO, include_pct=False)
        render_digits(fw / "Sm", "Sm", 18, 28, 22, (74, 222, 128, 255), font_path=FONT_MONO)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 232, "end_angle": 308, "fgcolor": "#4ADE80", "bgcolor": "#0E2C18", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "text", "type": "hour", "x": 64, "y": 138, "w": 144, "h": 106, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 138, "w": 144, "h": 106, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 130, "y": 294, "w": 76, "h": 28, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "left"},
        {"widget": "text", "type": "step", "x": 130, "y": 334, "w": 96, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "left"},
        {"widget": "text", "type": "calorie", "x": 298, "y": 294, "w": 90, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "left"},
        {"widget": "text", "type": "day", "x": 298, "y": 334, "w": 44, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "left"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 64, "y": 138, "w": 144, "h": 106, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 138, "w": 144, "h": 106, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_Terminal_01", "Krono Terminal", 1, bg, prev, items, fade, ["Hr", "Sm"], ["Hr"], assets)


# ── 9. Krono Eclipse (Astronomical Gold & Obsidian Corona) ────────────────────

def build_eclipse() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    corona = np.exp(-((r - 0.56) ** 2) * 90.0)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 5 + 150 * corona
    rgb[:, :, 1] = 5 + 114 * corona
    rgb[:, :, 2] = 8 + 44 * corona
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    rng = random.Random(42)
    for _ in range(90):
        ang = rng.uniform(0, math.tau)
        rad = rng.uniform(0.60, 0.95) * HC
        sx, sy = HC + math.cos(ang) * rad, HC + math.sin(ang) * rad
        sr = rng.uniform(0.6, 1.8) * SS
        d.ellipse([sx - sr, sy - sr, sx + sr, sy + sr], fill=(253, 230, 138, rng.randint(70, 190)))
    gold = (234, 179, 8, 220)
    d.ellipse([HC - 0.56 * HC, HC - 0.56 * HC, HC + 0.56 * HC, HC + 0.56 * HC], fill=(4, 4, 6, 255), outline=(253, 224, 71, 210), width=int(2.2 * SS))
    d.ellipse([HC - 0.95 * HC, HC - 0.95 * HC, HC + 0.95 * HC, HC + 0.95 * HC], outline=(234, 179, 8, 120), width=int(1.6 * SS))
    for i in range(12):
        a = math.radians(i * 30 - 90)
        sx, sy = HC + math.cos(a) * 188 * SS, HC + math.sin(a) * 188 * SS
        rad = (4.5 if i % 3 == 0 else 2.6) * SS
        d.ellipse([sx - rad, sy - rad, sx + rad, sy + rad], fill=(253, 224, 71, 255))
    d.text((HC, 152 * SS), "ECLIPSE", font=ImageFont.truetype(FONT_BOLD, 18 * SS), fill=(253, 224, 71, 215), anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(24, 146, 12, 126, lambda dr, px, py: (
        dr.polygon([(px, 10 * SS), (px - 6 * SS, py - 8 * SS), (px, py + 14 * SS), (px + 6 * SS, py - 8 * SS)], fill=(253, 224, 71, 255)),
    ))
    m_hand = make_hand(20, 198, 10, 178, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 4.5 * SS, py - 10 * SS), (px, py + 16 * SS), (px + 4.5 * SS, py - 10 * SS)], fill=(241, 245, 249, 255)),
    ))
    s_hand = make_hand(16, 232, 8, 192, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=(251, 191, 36, 255), width=int(1.8 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=(253, 224, 71, 255)),
    ))
    fh = make_hand(24, 146, 12, 126, lambda dr, px, py: dr.line([(px, 14 * SS), (px, py)], fill=(253, 224, 71, 210), width=int(3.0 * SS)))
    fm = make_hand(20, 198, 10, 178, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=(226, 232, 240, 210), width=int(2.4 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([16, 16, 450, 450], start=238, end=302, fill=(44, 34, 12, 255), width=4)
    pd.arc([16, 16, 450, 450], start=238, end=292, fill=(253, 224, 71, 255), width=4)
    pd.text((233, 302), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=(253, 224, 71, 235), anchor="mm")
    paste_rotated(prev, h_hand, 12, 126, 305)
    paste_rotated(prev, m_hand, 10, 178, 60)
    paste_rotated(prev, s_hand, 8, 192, 220)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 21, (253, 224, 71, 255))
        render_weekdays(fw / "Week", 74, 26, 19, (253, 224, 71, 235), (251, 146, 60, 255))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 16, "y": 16, "w": 434, "h": 434, "start_angle": 238, "end_angle": 302, "fgcolor": "#FDE047", "bgcolor": "#2C220C", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "array", "type": "week", "x": 174, "y": 289, "w": 74, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 252, "y": 289, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 24, 146, 12, 126, 305),
        pointer_item("min", "Minutes_8888.png", 20, 198, 10, 178, 60),
        pointer_item("second", "Seconds_8888.png", 16, 232, 8, 192, 220),
    ]
    fade = [
        pointer_item("hour", "Fade_Hours_8888.png", 24, 146, 12, 126, 305),
        pointer_item("min", "Fade_Minutes_8888.png", 20, 198, 10, 178, 60),
    ]
    return package_face("Krono_Eclipse_01", "Krono Eclipse", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


def main() -> None:
    print("Building 9 bespoke Krono watch faces...")
    builders = [
        build_bauhaus,
        build_cyberhud,
        build_solaris,
        build_fieldtac,
        build_neonpulse,
        build_monolith,
        build_abyss300,
        build_terminal,
        build_eclipse,
    ]
    results = [fn() for fn in builders]

    # Save 3x3 contact sheet for fast visual inspection
    cell = 280
    pad = 16
    sheet = Image.new("RGB", (cell * 3 + pad * 4, cell * 3 + pad * 4), (10, 11, 14))
    draw = ImageDraw.Draw(sheet)
    lbl_font = ImageFont.truetype(FONT_BOLD, 14)
    for idx, res in enumerate(results):
        r_idx, c_idx = divmod(idx, 3)
        x = pad + c_idx * (cell + pad)
        y = pad + r_idx * (cell + pad)
        thumb = res["_preview"].resize((cell - 28, cell - 28), Image.Resampling.LANCZOS)
        sheet.paste(thumb, (x + 14, y), thumb)
        draw.text((x + cell // 2, y + cell - 12), res["name"], font=lbl_font, fill=(226, 232, 240), anchor="mm")
    sheet.save("/tmp/krono_9_preview_sheet.png")
    print("Saved 3x3 contact sheet -> /tmp/krono_9_preview_sheet.png")


if __name__ == "__main__":
    main()
