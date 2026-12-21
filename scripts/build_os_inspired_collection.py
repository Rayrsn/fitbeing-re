#!/usr/bin/env python3
"""Procedural generator for 15 bespoke OS-inspired Krono watch faces.

5x Apple watchOS inspired
5x Google Pixel Watch / Wear OS inspired
5x Samsung Galaxy Watch / One UI Watch inspired

Target: Zeblaze Btalk 3 GPS (466x466 round AMOLED, Actions ATS3085S / Creek OS).
Generates 4x supersampled assets (2x for quadrant-warped Krono_GalaxyStretched_01),
live colons directly on BG_0565.bmp, faithful previews, zip packages, and 3 contact sheets.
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
FONT_EXTRABOLD = "/usr/share/fonts/TTF/FiraSans-ExtraBold.ttf"
FONT_COMP_HEAVY = "/usr/share/fonts/TTF/FiraSansCompressed-Heavy.ttf"
FONT_SERIF_BOLD = "/usr/share/fonts/gsfonts/P052-Bold.otf"


def hex_to_rgb(h: str) -> tuple[int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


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


def make_hand(w: int, h: int, px: int, py: int, draw_fn) -> Image.Image:
    img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img, "RGBA")
    draw_fn(draw, px * SS, py * SS)
    return img.resize((w, h), Image.Resampling.LANCZOS)


def pointer_item(
    p_type: str,
    pic: str,
    w: int,
    h: int,
    cx: int,
    cy: int,
    rot: int,
) -> dict[str, Any]:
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
        "size": 150,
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
    print(f"  Built {display_name:24s} -> {zip_path.name} ({kb} KB)")
    return {"name": display_name, "fileName": dial_name, "type": dial_type, "kb": kb, "sz": sz, "_preview": prev}


# ══════════════════════════════════════════════════════════════════════════════
# APPLE watchOS INSPIRED (5)
# ══════════════════════════════════════════════════════════════════════════════

def build_apple_wayfinder() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    lum = 6.0 + 10.0 * np.exp(-r * r * 2.4)
    rgb[:, :, 0] = lum
    rgb[:, :, 1] = lum * 1.02
    rgb[:, :, 2] = lum * 1.1
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    orange = (255, 107, 43, 255)
    white = (242, 244, 248, 255)
    muted = (148, 163, 184, 200)

    # Outer compass bezel ring
    d.ellipse([HC - 0.97 * HC, HC - 0.97 * HC, HC + 0.97 * HC, HC + 0.97 * HC], outline=(56, 62, 72, 220), width=int(2.2 * SS))
    d.ellipse([HC - 0.80 * HC, HC - 0.80 * HC, HC + 0.80 * HC, HC + 0.80 * HC], outline=(42, 48, 56, 200), width=int(1.6 * SS))
    f_comp = ImageFont.truetype(FONT_BOLD, 13 * SS)
    labels = {0: "N", 30: "30", 60: "60", 90: "E", 120: "120", 150: "150", 180: "S", 210: "210", 240: "240", 270: "W", 300: "300", 330: "330"}
    for deg in range(0, 360, 5):
        a = math.radians(deg - 90)
        ca, sa = math.cos(a), math.sin(a)
        if deg % 30 == 0:
            col = orange if deg in (0, 90, 180, 270) else (226, 232, 240, 220)
            d.text((HC + ca * 204 * SS, HC + sa * 204 * SS), labels[deg], font=f_comp, fill=col, anchor="mm")
        else:
            r1 = (176 if deg % 10 == 0 else 181) * SS
            d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 188 * SS, HC + sa * 188 * SS)], fill=muted if deg % 10 else white, width=int(1.5 * SS))
    # Red north pointer triangle
    d.polygon([(HC, 46 * SS), (HC - 8 * SS, 58 * SS), (HC + 8 * SS, 58 * SS)], fill=(255, 69, 58, 255))

    # 3 sub-dials: top battery, left steps, right kcal
    for cx, cy, lbl, col in [
        (233, 128, "BAT", (52, 211, 153, 235)),
        (134, 233, "STP", (56, 189, 248, 235)),
        (332, 233, "CAL", orange),
    ]:
        sr = 46 * SS
        d.ellipse([cx * SS - sr, cy * SS - sr, cx * SS + sr, cy * SS + sr], fill=(12, 14, 18, 230), outline=(44, 50, 60, 210), width=int(1.4 * SS))
        d.text((cx * SS, (cy + 20) * SS), lbl, font=ImageFont.truetype(FONT_BOLD, 13 * SS), fill=col, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(30, 140, 15, 120, lambda dr, px, py: (
        dr.polygon([(px, 12 * SS), (px - 9 * SS, 34 * SS), (px - 8 * SS, py + 12 * SS), (px + 8 * SS, py + 12 * SS), (px + 9 * SS, 34 * SS)], fill=white),
        dr.rectangle([px - 3 * SS, 30 * SS, px + 3 * SS, py - 24 * SS], fill=orange),
    ))
    m_hand = make_hand(24, 188, 12, 168, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 7 * SS, 30 * SS), (px - 6 * SS, py + 14 * SS), (px + 6 * SS, py + 14 * SS), (px + 7 * SS, 30 * SS)], fill=white),
        dr.rectangle([px - 2.5 * SS, 26 * SS, px + 2.5 * SS, py - 22 * SS], fill=(20, 22, 26, 255)),
    ))
    s_hand = make_hand(18, 216, 9, 176, lambda dr, px, py: (
        dr.line([(px, 8 * SS), (px, py + 26 * SS)], fill=orange, width=int(2.6 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=orange),
    ))
    fh = make_hand(30, 140, 15, 120, lambda dr, px, py: dr.rectangle([px - 5 * SS, 14 * SS, px + 5 * SS, py], outline=orange, width=int(2.4 * SS)))
    fm = make_hand(24, 188, 12, 168, lambda dr, px, py: dr.rectangle([px - 4 * SS, 10 * SS, px + 4 * SS, py], outline=white, width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    for (x, y, sz, fg, bgc, end_a) in [
        (187, 82, 92, (52, 211, 153, 255), (18, 42, 34, 255), 372),
        (88, 187, 92, (56, 189, 248, 255), (14, 34, 48, 255), 330),
        (286, 187, 92, orange, (48, 24, 12, 255), 295),
    ]:
        pd.arc([x, y, x + sz, y + sz], start=135, end=405, fill=bgc, width=5)
        pd.arc([x, y, x + sz, y + sz], start=135, end=end_a, fill=fg, width=5)
    fv = ImageFont.truetype(FONT_BOLD, 18)
    pd.text((233, 122), "88%", font=fv, fill=white, anchor="mm")
    pd.text((134, 227), "6420", font=fv, fill=white, anchor="mm")
    pd.text((332, 227), "418", font=fv, fill=white, anchor="mm")
    pd.text((233, 338), "MON 21", font=ImageFont.truetype(FONT_BOLD, 18), fill=orange, anchor="mm")
    paste_rotated(prev, h_hand, 15, 120, 305)
    paste_rotated(prev, m_hand, 12, 168, 60)
    paste_rotated(prev, s_hand, 9, 176, 215)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 15, 22, 18, white)
        render_weekdays(fw / "Week", 66, 24, 17, orange, white)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 187, "y": 82, "w": 92, "h": 92, "start_angle": 135, "end_angle": 405, "fgcolor": "#34D399", "bgcolor": "#122A22", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "arc", "type": "step", "x": 88, "y": 187, "w": 92, "h": 92, "start_angle": 135, "end_angle": 405, "fgcolor": "#38BDF8", "bgcolor": "#0E2230", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "arc", "type": "calorie", "x": 286, "y": 187, "w": 92, "h": 92, "start_angle": 135, "end_angle": 405, "fgcolor": "#FF6B2B", "bgcolor": "#30180C", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "text", "type": "battery", "x": 203, "y": 111, "w": 60, "h": 22, "fontnum": 11, "font": "Num", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 96, "y": 216, "w": 76, "h": 22, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 294, "y": 216, "w": 76, "h": 22, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 180, "y": 326, "w": 66, "h": 24, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 250, "y": 327, "w": 34, "h": 22, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 30, 140, 15, 120, 305),
        pointer_item("min", "Minutes_8888.png", 24, 188, 12, 168, 60),
        pointer_item("second", "Seconds_8888.png", 18, 216, 9, 176, 215),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 30, 140, 15, 120, 305), pointer_item("min", "Fade_Minutes_8888.png", 24, 188, 12, 168, 60)]
    return package_face("Krono_UltraWay_01", "Krono Ultra Wayfinder", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


def build_apple_california() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    lum = 0.55 + 0.45 * np.exp(-r * r * 2.2)
    rgb[:, :, 0] = 14 * lum
    rgb[:, :, 1] = 20 * lum
    rgb[:, :, 2] = 36 * lum
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    cream = (245, 237, 218, 255)
    gold = (224, 188, 118, 255)
    d.ellipse([HC - 0.94 * HC, HC - 0.94 * HC, HC + 0.94 * HC, HC + 0.94 * HC], outline=(224, 188, 118, 120), width=int(1.8 * SS))
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        r1 = (202 if i % 5 == 0 else 208) * SS
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 217 * SS, HC + sa * 217 * SS)], fill=gold if i % 5 == 0 else (245, 237, 218, 120), width=int((2.6 if i % 5 == 0 else 1.2) * SS))
    # California dial: 12 triangle, X/XI/I/II Roman, 3/9 horiz dashes, 6 vert dash, 4/5/7/8 Arabic
    f_num = ImageFont.truetype(FONT_SERIF_BOLD, 34 * SS)
    d.polygon([(HC, 50 * SS), (HC - 16 * SS, 78 * SS), (HC + 16 * SS, 78 * SS)], fill=cream)
    for txt, deg in [("I", 30), ("II", 60), ("4", 120), ("5", 150), ("7", 210), ("8", 240), ("X", 300), ("XI", 330)]:
        a = math.radians(deg - 90)
        d.text((HC + math.cos(a) * 162 * SS, HC + math.sin(a) * 162 * SS), txt, font=f_num, fill=cream, anchor="mm")
    d.rectangle([(HC + 142 * SS), HC - 5 * SS, (HC + 184 * SS), HC + 5 * SS], fill=cream)
    d.rectangle([(HC - 184 * SS), HC - 5 * SS, (HC - 142 * SS), HC + 5 * SS], fill=cream)
    d.rectangle([HC - 5 * SS, HC + 148 * SS, HC + 5 * SS, HC + 186 * SS], fill=cream)
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(28, 146, 14, 126, lambda dr, px, py: (
        dr.polygon([(px, 12 * SS), (px - 8 * SS, 34 * SS), (px - 6 * SS, py + 12 * SS), (px + 6 * SS, py + 12 * SS), (px + 8 * SS, 34 * SS)], fill=cream, outline=gold, width=int(2 * SS)),
    ))
    m_hand = make_hand(22, 198, 11, 178, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 6 * SS, 30 * SS), (px - 5 * SS, py + 14 * SS), (px + 5 * SS, py + 14 * SS), (px + 6 * SS, 30 * SS)], fill=cream, outline=gold, width=int(1.8 * SS)),
    ))
    s_hand = make_hand(16, 224, 8, 184, lambda dr, px, py: (
        dr.line([(px, 8 * SS), (px, py + 28 * SS)], fill=gold, width=int(2.2 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=gold),
    ))
    fh = make_hand(28, 146, 14, 126, lambda dr, px, py: dr.line([(px, 14 * SS), (px, py)], fill=gold, width=int(3.2 * SS)))
    fm = make_hand(22, 198, 11, 178, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=cream, width=int(2.6 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([20, 20, 446, 446], start=242, end=298, fill=(38, 36, 48, 255), width=4)
    pd.arc([20, 20, 446, 446], start=242, end=290, fill=gold, width=4)
    pd.text((233, 316), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=gold, anchor="mm")
    paste_rotated(prev, h_hand, 14, 126, 305)
    paste_rotated(prev, m_hand, 11, 178, 60)
    paste_rotated(prev, s_hand, 8, 184, 210)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 21, cream)
        render_weekdays(fw / "Week", 72, 26, 19, gold, cream)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 20, "y": 20, "w": 426, "h": 426, "start_angle": 242, "end_angle": 298, "fgcolor": "#E0BC76", "bgcolor": "#262430", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 303, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 303, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 28, 146, 14, 126, 305),
        pointer_item("min", "Minutes_8888.png", 22, 198, 11, 178, 60),
        pointer_item("second", "Seconds_8888.png", 16, 224, 8, 184, 210),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 28, 146, 14, 126, 305), pointer_item("min", "Fade_Minutes_8888.png", 22, 198, 11, 178, 60)]
    return package_face("Krono_California_01", "Krono California", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


def build_apple_solar() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    t = np.clip(yy / HI, 0, 1)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    # Twilight indigo -> dawn rose/amber glow -> deep ocean night below horizon
    horizon = np.exp(-((t - 0.56) ** 2) * 30.0)
    rgb[:, :, 0] = 10 + 170 * horizon * np.exp(-r * r * 1.4)
    rgb[:, :, 1] = 18 + 85 * horizon * np.exp(-r * r * 1.4)
    rgb[:, :, 2] = 48 * (1.0 - t * 0.65) + 40 * horizon
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    white = (248, 250, 252, 255)
    amber = (253, 186, 116, 255)
    # Solar path arc + glowing sun orb
    d.arc([58 * SS, 82 * SS, 408 * SS, 432 * SS], start=188, end=352, fill=(253, 186, 116, 165), width=int(2.4 * SS))
    sx, sy = (233 + math.cos(math.radians(-62)) * 175) * SS, (257 + math.sin(math.radians(-62)) * 175) * SS
    d.ellipse([sx - 18 * SS, sy - 18 * SS, sx + 18 * SS, sy + 18 * SS], fill=(253, 224, 71, 80))
    d.ellipse([sx - 10 * SS, sy - 10 * SS, sx + 10 * SS, sy + 10 * SS], fill=(255, 247, 200, 255))
    # 24h outer labels
    f_24 = ImageFont.truetype(FONT_BOLD, 14 * SS)
    for lbl, deg in [("00", 180), ("06", 270), ("12", 0), ("18", 90)]:
        a = math.radians(deg - 90)
        d.text((HC + math.cos(a) * 204 * SS, HC + math.sin(a) * 204 * SS), lbl, font=f_24, fill=(226, 232, 240, 215), anchor="mm")
    # Static colon on background for live watch
    d.text((HC, 232 * SS), ":", font=ImageFont.truetype(FONT_HEAVY, 88 * SS), fill=white, anchor="mm")
    d.text((152 * SS, 354 * SS), "BAT", font=ImageFont.truetype(FONT_BOLD, 14 * SS), fill=amber, anchor="mm")
    d.text((314 * SS, 354 * SS), "STEPS", font=ImageFont.truetype(FONT_BOLD, 14 * SS), fill=amber, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    fh = ImageFont.truetype(FONT_HEAVY, 88)
    pd.text((146, 235), "10", font=fh, fill=white, anchor="mm")
    pd.text((320, 235), "09", font=fh, fill=white, anchor="mm")
    pd.text((233, 152), "MON 21", font=ImageFont.truetype(FONT_BOLD, 20), fill=amber, anchor="mm")
    pd.text((152, 326), "88%", font=ImageFont.truetype(FONT_BOLD, 22), fill=white, anchor="mm")
    pd.text((314, 326), "6420", font=ImageFont.truetype(FONT_BOLD, 22), fill=white, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 64, 96, 88, white, font_path=FONT_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 18, 26, 22, white)
        render_weekdays(fw / "Week", 72, 26, 19, amber, white)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "array", "type": "week", "x": 175, "y": 139, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 139, "w": 38, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 82, "y": 187, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 187, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 114, "y": 313, "w": 76, "h": 26, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 266, "y": 313, "w": 96, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 82, "y": 187, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 187, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_SolarDial_01", "Krono Solar Horizon", 1, bg, prev, items, fade, ["Hr", "Sm", "Week"], ["Hr"], assets)


def build_apple_modular() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 8.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    orange = (255, 107, 43, 255)
    white = (248, 250, 252, 255)
    # Orange date pill at top
    d.rounded_rectangle([162 * SS, 82 * SS, 304 * SS, 124 * SS], radius=21 * SS, fill=(44, 20, 12, 255), outline=orange, width=int(2 * SS))
    # Dark glass telemetry dock across bottom
    d.rounded_rectangle([54 * SS, 294 * SS, 412 * SS, 378 * SS], radius=24 * SS, fill=(18, 22, 28, 255), outline=(48, 56, 70, 220), width=int(1.6 * SS))
    d.line([(174 * SS, 308 * SS), (174 * SS, 364 * SS)], fill=(48, 56, 70, 200), width=int(1.4 * SS))
    d.line([(292 * SS, 308 * SS), (292 * SS, 364 * SS)], fill=(48, 56, 70, 200), width=int(1.4 * SS))
    f_lb = ImageFont.truetype(FONT_BOLD, 14 * SS)
    d.text((116 * SS, 356 * SS), "STEPS", font=f_lb, fill=(56, 189, 248, 235), anchor="mm")
    d.text((233 * SS, 356 * SS), "BAT", font=f_lb, fill=(52, 211, 153, 235), anchor="mm")
    d.text((350 * SS, 356 * SS), "KCAL", font=f_lb, fill=orange, anchor="mm")
    d.text((HC, 206 * SS), ":", font=ImageFont.truetype(FONT_HEAVY, 92 * SS), fill=orange, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([10, 10, 456, 456], start=132, end=228, fill=(14, 34, 48, 255), width=7)
    pd.arc([10, 10, 456, 456], start=156, end=228, fill=(56, 189, 248, 255), width=7)
    pd.arc([10, 10, 456, 456], start=312, end=408, fill=(48, 22, 12, 255), width=7)
    pd.arc([10, 10, 456, 456], start=312, end=378, fill=orange, width=7)
    pd.arc([10, 10, 456, 456], start=236, end=304, fill=(14, 38, 30, 255), width=7)
    pd.arc([10, 10, 456, 456], start=236, end=295, fill=(52, 211, 153, 255), width=7)
    fh = ImageFont.truetype(FONT_HEAVY, 92)
    pd.text((142, 210), "10", font=fh, fill=white, anchor="mm")
    pd.text((324, 210), "09", font=fh, fill=white, anchor="mm")
    pd.text((233, 103), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=orange, anchor="mm")
    fv = ImageFont.truetype(FONT_BOLD, 21)
    pd.text((116, 326), "6420", font=fv, fill=white, anchor="mm")
    pd.text((233, 326), "88%", font=fv, fill=(52, 211, 153, 255), anchor="mm")
    pd.text((350, 326), "418", font=fv, fill=white, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 66, 100, 92, white, font_path=FONT_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 17, 26, 21, white)
        render_weekdays(fw / "Week", 68, 26, 19, orange, white)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "step", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 132, "end_angle": 228, "fgcolor": "#38BDF8", "bgcolor": "#0E2230", "radius": 7, "arc_width": 7, "mode": 0},
        {"widget": "arc", "type": "calorie", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 312, "end_angle": 408, "fgcolor": "#FF6B2B", "bgcolor": "#30160C", "radius": 7, "arc_width": 7, "mode": 0},
        {"widget": "arc", "type": "battery", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 236, "end_angle": 304, "fgcolor": "#34D399", "bgcolor": "#0E261E", "radius": 7, "arc_width": 7, "mode": 0},
        {"widget": "array", "type": "week", "x": 178, "y": 90, "w": 68, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 250, "y": 90, "w": 36, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 76, "y": 160, "w": 132, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 160, "w": 132, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 70, "y": 313, "w": 92, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 197, "y": 313, "w": 72, "h": 26, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 304, "y": 313, "w": 92, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 76, "y": 160, "w": 132, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 160, "w": 132, "h": 100, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_ModUltra_01", "Krono Modular Ultra", 1, bg, prev, items, fade, ["Hr", "Sm", "Week"], ["Hr"], assets)


def build_apple_metro() -> dict[str, Any]:
    _, _, r, theta = radial_coords()
    sun = 0.5 + 0.5 * np.cos(2.0 * theta - 0.6)
    lum = 0.45 + 0.55 * np.exp(-r * r * 1.9) + 0.25 * sun * (1.0 - np.clip(r, 0, 1))
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 10 * lum
    rgb[:, :, 1] = 46 * lum
    rgb[:, :, 2] = 34 * lum
    rgb[r > 0.99] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    gold = (230, 199, 139, 255)
    cream = (250, 240, 214, 255)
    d.ellipse([HC - 0.93 * HC, HC - 0.93 * HC, HC + 0.93 * HC, HC + 0.93 * HC], outline=gold, width=int(2.2 * SS))
    d.ellipse([HC - 0.87 * HC, HC - 0.87 * HC, HC + 0.87 * HC, HC + 0.87 * HC], outline=(230, 199, 139, 140), width=int(1.2 * SS))
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        d.line([(HC + ca * 204 * SS, HC + sa * 204 * SS), (HC + ca * 216 * SS, HC + sa * 216 * SS)], fill=gold if i % 5 == 0 else (230, 199, 139, 130), width=int((2.6 if i % 5 == 0 else 1.2) * SS))
    f_num = ImageFont.truetype(FONT_SERIF_BOLD, 34 * SS)
    for hr in range(1, 13):
        a = math.radians(hr * 30 - 90)
        d.text((HC + math.cos(a) * 164 * SS, HC + math.sin(a) * 164 * SS), str(hr), font=f_num, fill=gold, anchor="mm")
    d.rounded_rectangle([170 * SS, 294 * SS, 296 * SS, 336 * SS], radius=8 * SS, fill=(6, 26, 20, 255), outline=gold, width=int(1.6 * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(28, 146, 14, 126, lambda dr, px, py: (
        dr.polygon([(px, 12 * SS), (px - 9 * SS, 66 * SS), (px, py + 12 * SS), (px + 9 * SS, 66 * SS)], fill=gold),
    ))
    m_hand = make_hand(22, 198, 11, 178, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 7 * SS, 82 * SS), (px, py + 14 * SS), (px + 7 * SS, 82 * SS)], fill=cream),
    ))
    s_hand = make_hand(16, 224, 8, 184, lambda dr, px, py: (
        dr.line([(px, 8 * SS), (px, py + 26 * SS)], fill=gold, width=int(2.0 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=gold),
    ))
    fh = make_hand(28, 146, 14, 126, lambda dr, px, py: dr.line([(px, 14 * SS), (px, py)], fill=gold, width=int(3.0 * SS)))
    fm = make_hand(22, 198, 11, 178, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=cream, width=int(2.4 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([20, 20, 446, 446], start=242, end=298, fill=(20, 46, 36, 255), width=4)
    pd.arc([20, 20, 446, 446], start=242, end=290, fill=gold, width=4)
    pd.text((233, 315), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=gold, anchor="mm")
    paste_rotated(prev, h_hand, 14, 126, 305)
    paste_rotated(prev, m_hand, 11, 178, 60)
    paste_rotated(prev, s_hand, 8, 184, 210)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 20, cream)
        render_weekdays(fw / "Week", 72, 26, 18, gold, cream)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 20, "y": 20, "w": 426, "h": 426, "start_angle": 242, "end_angle": 298, "fgcolor": "#E6C78B", "bgcolor": "#142E24", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 302, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 302, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 28, 146, 14, 126, 305),
        pointer_item("min", "Minutes_8888.png", 22, 198, 11, 178, 60),
        pointer_item("second", "Seconds_8888.png", 16, 224, 8, 184, 210),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 28, 146, 14, 126, 305), pointer_item("min", "Fade_Minutes_8888.png", 22, 198, 11, 178, 60)]
    return package_face("Krono_MetroChrono_01", "Krono Metropolitan", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ══════════════════════════════════════════════════════════════════════════════
# GOOGLE PIXEL WATCH / WEAR OS INSPIRED (5)
# ══════════════════════════════════════════════════════════════════════════════

def build_pixel_concentric() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 2.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    mint = (167, 243, 208, 255)
    sky = (147, 197, 253, 255)
    f_rk = ImageFont.truetype(FONT_BOLD, 14 * SS)
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        if i % 5 == 0:
            lbl = f"{i:02d}" if i > 0 else "60"
            d.text((HC + ca * 198 * SS, HC + sa * 198 * SS), lbl, font=f_rk, fill=(148, 163, 184, 215), anchor="mm")
        else:
            d.line([(HC + ca * 192 * SS, HC + sa * 192 * SS), (HC + ca * 204 * SS, HC + sa * 204 * SS)], fill=(71, 85, 105, 160), width=int(1.4 * SS))
    # Material You pill framing centered digital time
    d.rounded_rectangle([62 * SS, 176 * SS, 404 * SS, 290 * SS], radius=57 * SS, fill=(18, 36, 30, 255), outline=mint, width=int(2.2 * SS))
    d.text((HC, 230 * SS), ":", font=ImageFont.truetype(FONT_EXTRABOLD, 86 * SS), fill=mint, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([10, 10, 456, 456], start=236, end=304, fill=(20, 40, 34, 255), width=6)
    pd.arc([10, 10, 456, 456], start=236, end=296, fill=mint, width=6)
    pd.arc([10, 10, 456, 456], start=56, end=124, fill=(18, 32, 48, 255), width=6)
    pd.arc([10, 10, 456, 456], start=56, end=106, fill=sky, width=6)
    fh = ImageFont.truetype(FONT_EXTRABOLD, 86)
    pd.text((146, 233), "10", font=fh, fill=(248, 250, 252, 255), anchor="mm")
    pd.text((320, 233), "09", font=fh, fill=mint, anchor="mm")
    pd.text((233, 128), "MON 21", font=ImageFont.truetype(FONT_BOLD, 20), fill=mint, anchor="mm")
    pd.text((152, 338), "88%", font=ImageFont.truetype(FONT_BOLD, 22), fill=mint, anchor="mm")
    pd.text((314, 338), "6420", font=ImageFont.truetype(FONT_BOLD, 22), fill=sky, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 62, 92, 86, (248, 250, 252, 255), font_path=FONT_EXTRABOLD, include_pct=False)
        render_digits(fw / "Mn", "Mn", 62, 92, 86, mint, font_path=FONT_EXTRABOLD, include_pct=False)
        render_digits(fw / "Sm", "Sm", 18, 26, 22, (241, 245, 249, 255))
        render_weekdays(fw / "Week", 72, 26, 19, mint, sky)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 236, "end_angle": 304, "fgcolor": "#A7F3D0", "bgcolor": "#142822", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "arc", "type": "step", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 56, "end_angle": 124, "fgcolor": "#93C5FD", "bgcolor": "#122030", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 115, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 115, "w": 38, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 84, "y": 187, "w": 124, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 187, "w": 124, "h": 92, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 114, "y": 325, "w": 76, "h": 26, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 266, "y": 325, "w": 96, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 84, "y": 187, "w": 124, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 187, "w": 124, "h": 92, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_PixelConcentric_01", "Krono Concentric", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


def build_pixel_pilot() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 2.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    coral = (253, 164, 175, 255)
    sky = (125, 211, 252, 255)
    white = (248, 250, 252, 255)
    f_card = ImageFont.truetype(FONT_HEAVY, 44 * SS)
    for txt, deg, col in [("12", 0, coral), ("3", 90, sky), ("6", 180, coral), ("9", 270, sky)]:
        a = math.radians(deg - 90)
        d.text((HC + math.cos(a) * 180 * SS, HC + math.sin(a) * 180 * SS), txt, font=f_card, fill=col, anchor="mm")
    for hr in range(12):
        if hr % 3 == 0:
            continue
        a = math.radians(hr * 30 - 90)
        ix, iy = HC + math.cos(a) * 182 * SS, HC + math.sin(a) * 182 * SS
        d.ellipse([ix - 9 * SS, iy - 9 * SS, ix + 9 * SS, iy + 9 * SS], fill=(226, 232, 240, 220))
    # Pill complication capsules at 9 & 3 inside ring
    d.rounded_rectangle([88 * SS, 208 * SS, 184 * SS, 258 * SS], radius=25 * SS, fill=(20, 24, 32, 255), outline=(64, 72, 88, 210), width=int(1.6 * SS))
    d.rounded_rectangle([282 * SS, 208 * SS, 378 * SS, 258 * SS], radius=25 * SS, fill=(20, 24, 32, 255), outline=(64, 72, 88, 210), width=int(1.6 * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(30, 140, 15, 120, lambda dr, px, py: dr.rounded_rectangle([px - 9 * SS, 10 * SS, px + 9 * SS, py + 12 * SS], radius=9 * SS, fill=white))
    m_hand = make_hand(24, 188, 12, 168, lambda dr, px, py: dr.rounded_rectangle([px - 6 * SS, 8 * SS, px + 6 * SS, py + 14 * SS], radius=6 * SS, fill=sky))
    s_hand = make_hand(18, 214, 9, 174, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 24 * SS)], fill=coral, width=int(3.0 * SS)),
        dr.ellipse([px - 6 * SS, py - 6 * SS, px + 6 * SS, py + 6 * SS], fill=coral),
    ))
    fh = make_hand(30, 140, 15, 120, lambda dr, px, py: dr.rounded_rectangle([px - 8 * SS, 12 * SS, px + 8 * SS, py], radius=8 * SS, outline=coral, width=int(2.4 * SS)))
    fm = make_hand(24, 188, 12, 168, lambda dr, px, py: dr.rounded_rectangle([px - 5 * SS, 10 * SS, px + 5 * SS, py], radius=5 * SS, outline=sky, width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    fv = ImageFont.truetype(FONT_BOLD, 20)
    pd.text((136, 233), "6420", font=fv, fill=sky, anchor="mm")
    pd.text((330, 233), "88%", font=fv, fill=coral, anchor="mm")
    pd.text((233, 330), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=white, anchor="mm")
    paste_rotated(prev, h_hand, 15, 120, 305)
    paste_rotated(prev, m_hand, 12, 168, 60)
    paste_rotated(prev, s_hand, 9, 174, 215)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 17, 24, 20, white)
        render_weekdays(fw / "Week", 72, 26, 19, coral, sky)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "text", "type": "step", "x": 92, "y": 221, "w": 88, "h": 24, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 294, "y": 221, "w": 72, "h": 24, "fontnum": 11, "font": "Num", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 175, "y": 317, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 318, "w": 36, "h": 24, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 30, 140, 15, 120, 305),
        pointer_item("min", "Minutes_8888.png", 24, 188, 12, 168, 60),
        pointer_item("second", "Seconds_8888.png", 18, 214, 9, 174, 215),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 30, 140, 15, 120, 305), pointer_item("min", "Fade_Minutes_8888.png", 24, 188, 12, 168, 60)]
    return package_face("Krono_PixelPilot_01", "Krono Pilot Bold", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


def build_pixel_bigtime() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 2.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    lav = (237, 233, 254, 255)
    vio = (167, 139, 250, 255)
    d.rounded_rectangle([160 * SS, 34 * SS, 306 * SS, 74 * SS], radius=20 * SS, fill=(32, 24, 52, 255), outline=vio, width=int(2 * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([12, 12, 454, 454], start=132, end=228, fill=(28, 22, 46, 255), width=8)
    pd.arc([12, 12, 454, 454], start=158, end=228, fill=vio, width=8)
    pd.arc([12, 12, 454, 454], start=312, end=408, fill=(28, 26, 40, 255), width=8)
    pd.arc([12, 12, 454, 454], start=312, end=392, fill=lav, width=8)
    fh = ImageFont.truetype(FONT_EXTRABOLD, 122)
    pd.text((233, 156), "10", font=fh, fill=lav, anchor="mm")
    pd.text((233, 302), "09", font=fh, fill=vio, anchor="mm")
    pd.text((233, 54), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=lav, anchor="mm")
    pd.text((233, 412), "6420", font=ImageFont.truetype(FONT_BOLD, 22), fill=vio, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 86, 124, 118, lav, font_path=FONT_EXTRABOLD, include_pct=False)
        render_digits(fw / "Mn", "Mn", 86, 124, 118, vio, font_path=FONT_EXTRABOLD, include_pct=False)
        render_digits(fw / "Sm", "Sm", 18, 26, 22, lav)
        render_weekdays(fw / "Week", 72, 26, 19, lav, vio)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "step", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 132, "end_angle": 228, "fgcolor": "#A78BFA", "bgcolor": "#1C162E", "radius": 8, "arc_width": 8, "mode": 0},
        {"widget": "arc", "type": "battery", "x": 12, "y": 12, "w": 442, "h": 442, "start_angle": 312, "end_angle": 408, "fgcolor": "#EDE9FE", "bgcolor": "#1C1A28", "radius": 8, "arc_width": 8, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 41, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 41, "w": 38, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 143, "y": 94, "w": 180, "h": 124, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 143, "y": 240, "w": 180, "h": 124, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 185, "y": 399, "w": 96, "h": 26, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 143, "y": 94, "w": 180, "h": 124, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 143, "y": 240, "w": 180, "h": 124, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_PixelBigTime_01", "Krono Big Time", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


def build_pixel_index() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 5.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    coral = (251, 146, 60, 255)
    white = (248, 250, 252, 255)
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        if i % 5 == 0:
            r1 = (176 if i % 15 == 0 else 188) * SS
            d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 218 * SS, HC + sa * 218 * SS)], fill=coral if i == 0 else white, width=int((7.5 if i % 15 == 0 else 5.0) * SS))
        else:
            d.line([(HC + ca * 204 * SS, HC + sa * 204 * SS), (HC + ca * 218 * SS, HC + sa * 218 * SS)], fill=(120, 128, 142, 160), width=int(1.8 * SS))
    for cx, cy, lbl, col in [(233, 126, "BAT", (52, 211, 153, 255)), (134, 233, "STP", (125, 211, 252, 255)), (332, 233, "CAL", coral)]:
        d.ellipse([(cx - 42) * SS, (cy - 42) * SS, (cx + 42) * SS, (cy + 42) * SS], fill=(16, 18, 22, 255), outline=(52, 58, 70, 210), width=int(1.8 * SS))
        d.text((cx * SS, (cy + 18) * SS), lbl, font=ImageFont.truetype(FONT_BOLD, 13 * SS), fill=col, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(28, 140, 14, 120, lambda dr, px, py: dr.rounded_rectangle([px - 8 * SS, 10 * SS, px + 8 * SS, py + 12 * SS], radius=8 * SS, fill=white))
    m_hand = make_hand(22, 188, 11, 168, lambda dr, px, py: dr.rounded_rectangle([px - 5.5 * SS, 8 * SS, px + 5.5 * SS, py + 14 * SS], radius=5 * SS, fill=white))
    s_hand = make_hand(18, 216, 9, 176, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 26 * SS)], fill=coral, width=int(2.6 * SS)),
        dr.ellipse([px - 6 * SS, py - 6 * SS, px + 6 * SS, py + 6 * SS], fill=coral),
    ))
    fh = make_hand(28, 140, 14, 120, lambda dr, px, py: dr.rounded_rectangle([px - 7 * SS, 12 * SS, px + 7 * SS, py], radius=7 * SS, outline=coral, width=int(2.4 * SS)))
    fm = make_hand(22, 188, 11, 168, lambda dr, px, py: dr.rounded_rectangle([px - 5 * SS, 10 * SS, px + 5 * SS, py], radius=5 * SS, outline=white, width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    fv = ImageFont.truetype(FONT_BOLD, 18)
    pd.text((233, 120), "88%", font=fv, fill=(52, 211, 153, 255), anchor="mm")
    pd.text((134, 227), "6420", font=fv, fill=(125, 211, 252, 255), anchor="mm")
    pd.text((332, 227), "418", font=fv, fill=coral, anchor="mm")
    pd.text((233, 336), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=white, anchor="mm")
    paste_rotated(prev, h_hand, 14, 120, 305)
    paste_rotated(prev, m_hand, 11, 168, 60)
    paste_rotated(prev, s_hand, 9, 176, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 15, 22, 18, white)
        render_weekdays(fw / "Week", 72, 26, 19, coral, white)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "text", "type": "battery", "x": 203, "y": 109, "w": 60, "h": 22, "fontnum": 11, "font": "Num", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 96, "y": 216, "w": 76, "h": 22, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 294, "y": 216, "w": 76, "h": 22, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 175, "y": 323, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 325, "w": 36, "h": 22, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 28, 140, 14, 120, 305),
        pointer_item("min", "Minutes_8888.png", 22, 188, 11, 168, 60),
        pointer_item("second", "Seconds_8888.png", 18, 216, 9, 176, 212),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 28, 140, 14, 120, 305), pointer_item("min", "Fade_Minutes_8888.png", 22, 188, 11, 168, 60)]
    return package_face("Krono_PixelIndex_01", "Krono Index", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


def build_pixel_active() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 2.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    grn = (52, 211, 153, 255)
    amb = (251, 191, 36, 255)
    blu = (96, 165, 250, 255)
    white = (248, 250, 252, 255)
    d.text((HC, 224 * SS), ":", font=ImageFont.truetype(FONT_HEAVY, 86 * SS), fill=white, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    # 3 nested concentric fitness rings
    for inset, fg, bgc, end_a in [
        (10, grn, (14, 38, 30, 255), 340),
        (26, amb, (42, 32, 10, 255), 290),
        (42, blu, (14, 28, 48, 255), 375),
    ]:
        pd.arc([inset, inset, SIZE - inset, SIZE - inset], start=130, end=410, fill=bgc, width=10)
        pd.arc([inset, inset, SIZE - inset, SIZE - inset], start=130, end=end_a, fill=fg, width=10)
    fh = ImageFont.truetype(FONT_HEAVY, 86)
    pd.text((148, 226), "10", font=fh, fill=white, anchor="mm")
    pd.text((318, 226), "09", font=fh, fill=white, anchor="mm")
    pd.text((233, 146), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=grn, anchor="mm")
    fv = ImageFont.truetype(FONT_BOLD, 20)
    pd.text((134, 314), "6420", font=fv, fill=grn, anchor="mm")
    pd.text((233, 314), "418", font=fv, fill=amb, anchor="mm")
    pd.text((332, 314), "88%", font=fv, fill=blu, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 62, 92, 86, white, font_path=FONT_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 16, 24, 20, white)
        render_weekdays(fw / "Week", 72, 26, 19, grn, amb)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "step", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 130, "end_angle": 410, "fgcolor": "#34D399", "bgcolor": "#0E261E", "radius": 10, "arc_width": 10, "mode": 0},
        {"widget": "arc", "type": "calorie", "x": 26, "y": 26, "w": 414, "h": 414, "start_angle": 130, "end_angle": 410, "fgcolor": "#FBBF24", "bgcolor": "#2A200A", "radius": 10, "arc_width": 10, "mode": 0},
        {"widget": "arc", "type": "battery", "x": 42, "y": 42, "w": 382, "h": 382, "start_angle": 130, "end_angle": 410, "fgcolor": "#60A5FA", "bgcolor": "#0E1C30", "radius": 10, "arc_width": 10, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 133, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 134, "w": 36, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 86, "y": 180, "w": 124, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 180, "w": 124, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 92, "y": 302, "w": 84, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 195, "y": 302, "w": 76, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 298, "y": 302, "w": 68, "h": 24, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 86, "y": 180, "w": 124, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 180, "w": 124, "h": 92, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_PixelActive_01", "Krono Active Rings", 1, bg, prev, items, fade, ["Hr", "Sm", "Week"], ["Hr"], assets)


# ══════════════════════════════════════════════════════════════════════════════
# SAMSUNG GALAXY WATCH / ONE UI WATCH INSPIRED (5)
# ══════════════════════════════════════════════════════════════════════════════

def build_galaxy_ultra() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    bez = (r >= 0.90) & (r <= 0.992)
    rgb[bez] = (34, 38, 44)
    rgb[r < 0.90] = (8, 10, 14)
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    orange = (255, 92, 0, 255)
    white = (248, 250, 252, 255)
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        r1 = (212 if i % 15 == 0 else (216 if i % 5 == 0 else 220)) * SS
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 228 * SS, HC + sa * 228 * SS)], fill=orange if i % 15 == 0 else (180, 190, 204, 190), width=int((4.2 if i % 15 == 0 else 1.8) * SS))
    # 3 dark-titanium circular gauge pods at bottom
    for cx, cy, lbl, col in [(132, 326, "STEPS", (56, 189, 248, 255)), (233, 336, "BAT", (52, 211, 153, 255)), (334, 326, "KCAL", orange)]:
        d.ellipse([(cx - 44) * SS, (cy - 44) * SS, (cx + 44) * SS, (cy + 44) * SS], fill=(18, 22, 28, 255), outline=(64, 72, 84, 230), width=int(2.0 * SS))
        d.text((cx * SS, (cy + 18) * SS), lbl, font=ImageFont.truetype(FONT_BOLD, 13 * SS), fill=col, anchor="mm")
    d.rounded_rectangle([162 * SS, 74 * SS, 304 * SS, 114 * SS], radius=12 * SS, fill=(26, 20, 16, 255), outline=orange, width=int(1.8 * SS))
    d.text((HC, 196 * SS), ":", font=ImageFont.truetype(FONT_COMP_HEAVY, 96 * SS), fill=white, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    fh = ImageFont.truetype(FONT_COMP_HEAVY, 96)
    pd.text((152, 200), "10", font=fh, fill=white, anchor="mm")
    pd.text((314, 200), "09", font=fh, fill=orange, anchor="mm")
    pd.text((233, 94), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=orange, anchor="mm")
    fv = ImageFont.truetype(FONT_BOLD, 19)
    pd.text((132, 319), "6420", font=fv, fill=white, anchor="mm")
    pd.text((233, 329), "88%", font=fv, fill=(52, 211, 153, 255), anchor="mm")
    pd.text((334, 319), "418", font=fv, fill=white, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 58, 102, 96, white, font_path=FONT_COMP_HEAVY, include_pct=False)
        render_digits(fw / "Mn", "Mn", 58, 102, 96, orange, font_path=FONT_COMP_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 16, 24, 19, white)
        render_weekdays(fw / "Week", 68, 24, 18, orange, white)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "array", "type": "week", "x": 178, "y": 82, "w": 68, "h": 24, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 250, "y": 82, "w": 36, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 94, "y": 149, "w": 116, "h": 102, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 149, "w": 116, "h": 102, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 92, "y": 307, "w": 80, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 201, "y": 317, "w": 64, "h": 24, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 294, "y": 307, "w": 80, "h": 24, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 94, "y": 149, "w": 116, "h": 102, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 256, "y": 149, "w": 116, "h": 102, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_GalaxyUltra_01", "Krono Ultra Info", 1, bg, prev, items, fade, ["Hr", "Mn", "Sm", "Week"], ["Hr", "Mn"], assets)


def build_galaxy_pro_analog() -> dict[str, Any]:
    _, _, r, theta = radial_coords()
    sun = 0.5 + 0.5 * np.cos(2.0 * theta - 0.8)
    lum = 0.4 + 0.6 * np.exp(-r * r * 2.0) + 0.2 * sun
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 22 * lum
    rgb[:, :, 1] = 26 * lum
    rgb[:, :, 2] = 30 * lum
    bez = (r >= 0.86) & (r <= 0.992)
    rgb[bez] = (28, 32, 38)
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    lime = (217, 249, 157, 255)
    white = (241, 245, 249, 255)
    f_bz = ImageFont.truetype(FONT_BOLD, 20 * SS)
    for txt, deg in [("60", 0), ("15", 90), ("30", 180), ("45", 270)]:
        a = math.radians(deg - 90)
        d.text((HC + math.cos(a) * 214 * SS, HC + math.sin(a) * 214 * SS), txt, font=f_bz, fill=lime if deg == 0 else white, anchor="mm")
    for i in range(60):
        if i % 15 == 0:
            continue
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        r1 = (206 if i % 5 == 0 else 212) * SS
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 224 * SS, HC + sa * 224 * SS)], fill=white if i % 5 == 0 else (148, 163, 184, 150), width=int((3.2 if i % 5 == 0 else 1.4) * SS))
    for cx, cy, lbl in [(132, 233, "STEPS"), (334, 233, "KCAL")]:
        d.ellipse([(cx - 50) * SS, (cy - 50) * SS, (cx + 50) * SS, (cy + 50) * SS], fill=(14, 18, 22, 255), outline=(72, 82, 94, 220), width=int(2.0 * SS))
        d.text((cx * SS, (cy + 22) * SS), lbl, font=ImageFont.truetype(FONT_BOLD, 13 * SS), fill=lime, anchor="mm")
    d.rounded_rectangle([170 * SS, 316 * SS, 296 * SS, 356 * SS], radius=8 * SS, fill=(14, 18, 22, 255), outline=lime, width=int(1.6 * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(32, 142, 16, 122, lambda dr, px, py: (
        dr.polygon([(px, 10 * SS), (px - 10 * SS, 36 * SS), (px - 8 * SS, py + 12 * SS), (px + 8 * SS, py + 12 * SS), (px + 10 * SS, 36 * SS)], fill=white),
        dr.rectangle([px - 4 * SS, 34 * SS, px + 4 * SS, py - 24 * SS], fill=lime),
    ))
    m_hand = make_hand(26, 192, 13, 172, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 8 * SS, 32 * SS), (px - 6 * SS, py + 14 * SS), (px + 6 * SS, py + 14 * SS), (px + 8 * SS, 32 * SS)], fill=white),
        dr.rectangle([px - 3 * SS, 32 * SS, px + 3 * SS, py - 22 * SS], fill=lime),
    ))
    s_hand = make_hand(18, 218, 9, 178, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=lime, width=int(2.4 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=lime),
    ))
    fh = make_hand(32, 142, 16, 122, lambda dr, px, py: dr.rectangle([px - 6 * SS, 14 * SS, px + 6 * SS, py], outline=lime, width=int(2.4 * SS)))
    fm = make_hand(26, 192, 13, 172, lambda dr, px, py: dr.rectangle([px - 5 * SS, 10 * SS, px + 5 * SS, py], outline=white, width=int(2.2 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([42, 42, 424, 424], start=240, end=300, fill=(32, 38, 32, 255), width=5)
    pd.arc([42, 42, 424, 424], start=240, end=292, fill=lime, width=5)
    fv = ImageFont.truetype(FONT_BOLD, 19)
    pd.text((132, 227), "6420", font=fv, fill=white, anchor="mm")
    pd.text((334, 227), "418", font=fv, fill=white, anchor="mm")
    pd.text((233, 336), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=lime, anchor="mm")
    paste_rotated(prev, h_hand, 16, 122, 305)
    paste_rotated(prev, m_hand, 13, 172, 60)
    paste_rotated(prev, s_hand, 9, 178, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 16, 24, 19, white)
        render_weekdays(fw / "Week", 72, 26, 18, lime, white)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 42, "y": 42, "w": 382, "h": 382, "start_angle": 240, "end_angle": 300, "fgcolor": "#D9F99D", "bgcolor": "#202620", "radius": 5, "arc_width": 5, "mode": 0},
        {"widget": "text", "type": "step", "x": 92, "y": 215, "w": 80, "h": 24, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 294, "y": 215, "w": 80, "h": 24, "fontnum": 10, "font": "Num", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "array", "type": "week", "x": 175, "y": 323, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 324, "w": 36, "h": 24, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 32, 142, 16, 122, 305),
        pointer_item("min", "Minutes_8888.png", 26, 192, 13, 172, 60),
        pointer_item("second", "Seconds_8888.png", 18, 218, 9, 178, 212),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 32, 142, 16, 122, 305), pointer_item("min", "Fade_Minutes_8888.png", 26, 192, 13, 172, 60)]
    return package_face("Krono_GalaxyProAnalog_01", "Krono Pro Analog", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


def build_galaxy_stretched() -> dict[str, Any]:
    # Reuse Fong's elliptical-grid quadrant warp from build_quad_collection
    import sys
    sys.path.insert(0, str(REPO_ROOT / "scripts"))
    import build_quad_collection as bq

    spec = {
        "fileName": "Krono_GalaxyStretched_01",
        "name": "Krono Stretched",
        "font": FONT_COMP_HEAVY,
        "inflate": 0,
        "blend": 0.96,
        "pad_frac": 0.02,
        "r_outer": 225.0,
        "colors": {
            "hourhi": "#3B82F6",
            "hourlo": "#3B82F6",
            "minhi": "#22D3EE",
            "minlo": "#22D3EE",
        },
    }
    res = bq.build_face(spec)
    return {"name": res["name"], "fileName": res["fileName"], "type": 6, "kb": res["packageSize"], "sz": res["zipBytes"], "_preview": res["_preview"]}


def build_galaxy_dash() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 6.0, dtype=np.float32)
    rgb[r > 0.99] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    card_fill = (20, 24, 32, 255)
    card_bdr = (48, 56, 72, 230)
    cyan = (34, 211, 238, 255)
    amber = (251, 191, 36, 255)
    white = (248, 250, 252, 255)
    # Bento tiles
    d.rounded_rectangle([118 * SS, 72 * SS, 348 * SS, 120 * SS], radius=18 * SS, fill=card_fill, outline=card_bdr, width=int(1.8 * SS))
    d.rounded_rectangle([54 * SS, 136 * SS, 412 * SS, 268 * SS], radius=24 * SS, fill=card_fill, outline=card_bdr, width=int(1.8 * SS))
    d.rounded_rectangle([68 * SS, 286 * SS, 224 * SS, 376 * SS], radius=20 * SS, fill=card_fill, outline=(34, 211, 238, 120), width=int(1.8 * SS))
    d.rounded_rectangle([242 * SS, 286 * SS, 398 * SS, 376 * SS], radius=20 * SS, fill=card_fill, outline=(251, 191, 36, 120), width=int(1.8 * SS))
    d.text((HC, 198 * SS), ":", font=ImageFont.truetype(FONT_HEAVY, 90 * SS), fill=cyan, anchor="mm")
    f_lb = ImageFont.truetype(FONT_BOLD, 14 * SS)
    d.text((146 * SS, 352 * SS), "STEPS", font=f_lb, fill=cyan, anchor="mm")
    d.text((320 * SS, 352 * SS), "KCAL", font=f_lb, fill=amber, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([10, 10, 456, 456], start=236, end=304, fill=(18, 30, 40, 255), width=6)
    pd.arc([10, 10, 456, 456], start=236, end=295, fill=cyan, width=6)
    fh = ImageFont.truetype(FONT_HEAVY, 90)
    pd.text((144, 202), "10", font=fh, fill=white, anchor="mm")
    pd.text((322, 202), "09", font=fh, fill=white, anchor="mm")
    ft = ImageFont.truetype(FONT_BOLD, 19)
    pd.text((186, 96), "MON 21", font=ft, fill=white, anchor="mm")
    pd.text((294, 96), "88%", font=ft, fill=cyan, anchor="mm")
    fv = ImageFont.truetype(FONT_BOLD, 24)
    pd.text((146, 318), "6420", font=fv, fill=white, anchor="mm")
    pd.text((320, 318), "418", font=fv, fill=white, anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 64, 96, 90, white, font_path=FONT_HEAVY, include_pct=False)
        render_digits(fw / "Sm", "Sm", 18, 28, 23, white)
        render_weekdays(fw / "Week", 68, 26, 18, white, amber)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 10, "y": 10, "w": 446, "h": 446, "start_angle": 236, "end_angle": 304, "fgcolor": "#22D3EE", "bgcolor": "#121E28", "radius": 6, "arc_width": 6, "mode": 0},
        {"widget": "array", "type": "week", "x": 134, "y": 83, "w": 68, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 204, "y": 82, "w": 38, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "battery", "x": 258, "y": 82, "w": 72, "h": 28, "fontnum": 11, "font": "Sm", "unit_count": 10, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "hour", "x": 80, "y": 154, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 154, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "step", "x": 96, "y": 304, "w": 100, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "calorie", "x": 270, "y": 304, "w": 100, "h": 28, "fontnum": 10, "font": "Sm", "min_numwidth": 1, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 80, "y": 154, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 258, "y": 154, "w": 128, "h": 96, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_GalaxyDash_01", "Krono Info Brick", 1, bg, prev, items, fade, ["Hr", "Sm", "Week"], ["Hr"], assets)


def build_galaxy_perpetual() -> dict[str, Any]:
    _, _, r, theta = radial_coords()
    sun = 0.5 + 0.5 * np.cos(2.0 * theta - 0.5)
    lum = 0.4 + 0.6 * np.exp(-r * r * 1.9) + 0.28 * sun * (1.0 - np.clip(r, 0, 1))
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 74 * lum
    rgb[:, :, 1] = 12 * lum
    rgb[:, :, 2] = 22 * lum
    bez = (r >= 0.925) & (r <= 0.992)
    sh = 0.55 + 0.45 * np.cos(2.0 * theta + 0.7)
    rgb[bez, 0] = 200 * sh[bez]
    rgb[bez, 1] = 206 * sh[bez]
    rgb[bez, 2] = 216 * sh[bez]
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    silver = (232, 236, 244, 255)
    d.ellipse([HC - 0.925 * HC, HC - 0.925 * HC, HC + 0.925 * HC, HC + 0.925 * HC], outline=silver, width=int(2 * SS))
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        if i == 0:
            continue
        elif i % 5 == 0:
            d.line([(HC + ca * 172 * SS, HC + sa * 172 * SS), (HC + ca * 206 * SS, HC + sa * 206 * SS)], fill=silver, width=int((6.2 if i % 15 == 0 else 4.0) * SS))
        else:
            d.line([(HC + ca * 198 * SS, HC + sa * 198 * SS), (HC + ca * 206 * SS, HC + sa * 206 * SS)], fill=(232, 236, 244, 120), width=int(1.2 * SS))
    d.text((HC, 58 * SS), "XII", font=ImageFont.truetype(FONT_SERIF_BOLD, 34 * SS), fill=silver, anchor="mm")
    d.text((HC, 134 * SS), "PERPETUAL", font=ImageFont.truetype(FONT_BOLD, 14 * SS), fill=(232, 236, 244, 215), anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(30, 148, 15, 128, lambda dr, px, py: (
        dr.polygon([(px, 12 * SS), (px - 9 * SS, py - 10 * SS), (px, py + 14 * SS), (px + 9 * SS, py - 10 * SS)], fill=silver),
        dr.polygon([(px, 12 * SS), (px, py + 14 * SS), (px + 9 * SS, py - 10 * SS)], fill=(156, 166, 180, 255)),
    ))
    m_hand = make_hand(24, 198, 12, 178, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 7 * SS, py - 12 * SS), (px, py + 16 * SS), (px + 7 * SS, py - 12 * SS)], fill=silver),
        dr.polygon([(px, 8 * SS), (px, py + 16 * SS), (px + 7 * SS, py - 12 * SS)], fill=(166, 176, 190, 255)),
    ))
    s_hand = make_hand(16, 224, 8, 184, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=silver, width=int(2.0 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=silver),
    ))
    fh = make_hand(30, 148, 15, 128, lambda dr, px, py: dr.line([(px, 14 * SS), (px, py)], fill=silver, width=int(3.0 * SS)))
    fm = make_hand(24, 198, 12, 178, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=silver, width=int(2.4 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.arc([20, 20, 446, 446], start=242, end=298, fill=(60, 18, 28, 255), width=4)
    pd.arc([20, 20, 446, 446], start=242, end=292, fill=silver, width=4)
    pd.text((233, 316), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=silver, anchor="mm")
    paste_rotated(prev, h_hand, 15, 128, 305)
    paste_rotated(prev, m_hand, 12, 178, 60)
    paste_rotated(prev, s_hand, 8, 184, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 21, silver)
        render_weekdays(fw / "Week", 72, 26, 19, silver, (253, 164, 175, 255))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "arc", "type": "battery", "x": 20, "y": 20, "w": 426, "h": 426, "start_angle": 242, "end_angle": 298, "fgcolor": "#E8ECF4", "bgcolor": "#3C121C", "radius": 4, "arc_width": 4, "mode": 0},
        {"widget": "array", "type": "week", "x": 175, "y": 303, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 303, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 30, 148, 15, 128, 305),
        pointer_item("min", "Minutes_8888.png", 24, 198, 12, 178, 60),
        pointer_item("second", "Seconds_8888.png", 16, 224, 8, 184, 212),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 30, 148, 15, 128, 305), pointer_item("min", "Fade_Minutes_8888.png", 24, 198, 12, 178, 60)]
    return package_face("Krono_GalaxyPerpetual_01", "Krono Perpetual", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


def save_sheet(results: list[dict[str, Any]], out_path: str) -> None:
    cell = 260
    pad = 16
    sheet = Image.new("RGB", (cell * 5 + pad * 6, cell + 34 + pad * 2), (10, 11, 14))
    draw = ImageDraw.Draw(sheet)
    lbl_font = ImageFont.truetype(FONT_BOLD, 14)
    for idx, res in enumerate(results):
        x = pad + idx * (cell + pad)
        y = pad
        thumb = res["_preview"].resize((cell, cell), Image.Resampling.LANCZOS)
        sheet.paste(thumb, (x, y), thumb)
        draw.text((x + cell // 2, y + cell + 18), res["name"], font=lbl_font, fill=(226, 232, 240), anchor="mm")
    sheet.save(out_path)
    print(f"Saved contact sheet -> {out_path}")


def main() -> None:
    print("Building 5 Apple watchOS inspired faces...")
    apple = [
        build_apple_wayfinder(),
        build_apple_california(),
        build_apple_solar(),
        build_apple_modular(),
        build_apple_metro(),
    ]
    save_sheet(apple, "/tmp/krono_os_apple_5.png")

    print("Building 5 Google Pixel Watch / Wear OS inspired faces...")
    pixel = [
        build_pixel_concentric(),
        build_pixel_pilot(),
        build_pixel_bigtime(),
        build_pixel_index(),
        build_pixel_active(),
    ]
    save_sheet(pixel, "/tmp/krono_os_pixel_5.png")

    print("Building 5 Samsung Galaxy Watch / One UI Watch inspired faces...")
    galaxy = [
        build_galaxy_ultra(),
        build_galaxy_pro_analog(),
        build_galaxy_stretched(),
        build_galaxy_dash(),
        build_galaxy_perpetual(),
    ]
    save_sheet(galaxy, "/tmp/krono_os_galaxy_5.png")


if __name__ == "__main__":
    main()
