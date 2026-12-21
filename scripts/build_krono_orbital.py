#!/usr/bin/env python3
"""Procedural generator for the bespoke 'Krono Orbital' (Krono_Orbital_01) watch face.

Target: Zeblaze Btalk 3 GPS (466x466 round AMOLED, Actions ATS3085S / Creek OS).
Generates 4x supersampled studio-lit aerospace chronograph assets, dial.json,
file.json, watch-side preview_0565.bmp, high-res preview.png, and zip package.
"""

from __future__ import annotations

import json
import math
import zipfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_FOLDER_NAME = "Krono_Orbital_01"
DIAL_NAME = "Krono_Orbital_01"
OUT_DIR = REPO_ROOT / "watchfaces" / "custom" / OUT_FOLDER_NAME
FW_DIR = OUT_DIR / "extracted" / "firmware"

SIZE = 466
CENTER = 233
SS = 4  # 4x supersampling for crisp anti-aliased geometry
HI = SIZE * SS
HC = CENTER * SS


def find_font(bold: bool = True) -> str:
    candidates = [
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf" if bold else "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/noto/NotoSans-Bold.ttf" if bold else "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Bold.ttf" if bold else "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    ]
    for p in candidates:
        if Path(p).exists():
            return p
    raise FileNotFoundError("No sans-serif TTF font found on system")


FONT_BOLD = find_font(True)
FONT_REG = find_font(False)


def render_background() -> Image.Image:
    """Studio-lit obsidian sunburst dial with brushed titanium bezel and sub-dials."""
    yy, xx = np.mgrid[0:HI, 0:HI].astype(np.float32)
    dx = xx - HC
    dy = yy - HC
    r = np.sqrt(dx * dx + dy * dy) / (HC)
    theta = np.arctan2(dy, dx)

    # Radial obsidian base with gentle vertical studio sheen + subtle circular brushing
    sunburst = 0.5 + 0.5 * np.cos(2.0 * theta - 0.9)
    brush = np.sin(r * 260.0) * 0.5 + 0.5
    top_light = np.clip(1.0 - (yy / HI) * 0.95, 0.0, 1.0)

    lum = 6.0 + 14.0 * np.exp(-r * r * 2.4) + 5.5 * sunburst * np.clip(1.0 - r, 0.0, 1.0)
    lum += 1.8 * brush * np.clip(r, 0.15, 0.95) + 4.0 * top_light * np.clip(1.0 - r * 1.1, 0.0, 1.0)

    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = lum * 0.92
    rgb[:, :, 1] = lum * 1.02
    rgb[:, :, 2] = lum * 1.24

    # Outer bezel ring metallic gradient
    bezel_mask = (r >= 0.915) & (r <= 0.992)
    b_sheen = 26.0 + 48.0 * (0.5 + 0.5 * np.cos(2.0 * theta + 0.8)) + 16.0 * top_light
    rgb[bezel_mask, 0] = b_sheen[bezel_mask] * 0.95
    rgb[bezel_mask, 1] = b_sheen[bezel_mask] * 1.0
    rgb[bezel_mask, 2] = b_sheen[bezel_mask] * 1.08

    # Dark edge vignette outside bezel
    rgb[r > 0.992] = 0.0

    # Recessed chapter track
    chap_mask = (r >= 0.805) & (r <= 0.910)
    rgb[chap_mask] *= 0.62

    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), mode="RGB")
    draw = ImageDraw.Draw(img, "RGBA")

    # Crisp metallic hairline rings
    for rad, col, width in [
        (0.990 * HC, (110, 122, 140, 190), 2 * SS),
        (0.915 * HC, (85, 96, 114, 180), 2 * SS),
        (0.805 * HC, (48, 56, 70, 200), int(1.5 * SS)),
        (0.640 * HC, (38, 46, 58, 130), int(1.2 * SS)),
    ]:
        draw.ellipse([HC - rad, HC - rad, HC + rad, HC + rad], outline=col, width=width)

    # 60 minute ticks + 12 applied luminous baton hour indices
    for i in range(60):
        ang = math.radians(i * 6 - 90)
        ca, sa = math.cos(ang), math.sin(ang)
        if i % 5 == 0:
            # Major hour baton (double baton at 12 o'clock)
            r_in = 0.72 * HC if i % 15 == 0 else 0.75 * HC
            r_out = 0.885 * HC
            if i == 0:
                px, py = -sa * 5.2 * SS, ca * 5.2 * SS
                for side in (-1, 1):
                    x1, y1 = HC + ca * r_in + px * side, HC + sa * r_in + py * side
                    x2, y2 = HC + ca * r_out + px * side, HC + sa * r_out + py * side
                    draw.line([(x1, y1), (x2, y2)], fill=(230, 240, 252, 255), width=int(5.2 * SS))
                    draw.line([(x1, y1), (x2, y2)], fill=(125, 211, 252, 255), width=int(2.2 * SS))
            else:
                x1, y1 = HC + ca * r_in, HC + sa * r_in
                x2, y2 = HC + ca * r_out, HC + sa * r_out
                w_outer = int(6.5 * SS if i % 15 == 0 else 4.8 * SS)
                w_inner = int(2.6 * SS if i % 15 == 0 else 1.8 * SS)
                draw.line([(x1, y1), (x2, y2)], fill=(215, 224, 236, 245), width=w_outer)
                lume = (255, 110, 96, 255) if i == 30 else (186, 230, 253, 255)
                draw.line([(x1, y1), (x2, y2)], fill=lume, width=w_inner)
        else:
            r_in = 0.85 * HC
            r_out = 0.888 * HC
            x1, y1 = HC + ca * r_in, HC + sa * r_in
            x2, y2 = HC + ca * r_out, HC + sa * r_out
            draw.line([(x1, y1), (x2, y2)], fill=(120, 134, 152, 165), width=int(1.6 * SS))

    # Recessed Sub-dials: Steps (9 o'clock) & Calories (3 o'clock)
    for cx, cy, label, accent in [
        (125 * SS, 233 * SS, "STEPS", (56, 189, 248, 210)),
        (341 * SS, 233 * SS, "KCAL", (251, 146, 60, 210)),
    ]:
        sr = 58 * SS
        # Subtle recessed fill
        draw.ellipse([cx - sr, cy - sr, cx + sr, cy + sr], fill=(7, 10, 15, 210), outline=(44, 54, 68, 220), width=int(1.5 * SS))
        inner = 48 * SS
        draw.ellipse([cx - inner, cy - inner, cx + inner, cy + inner], outline=(28, 36, 48, 180), width=int(1.0 * SS))
        # Micro radial tick marks inside sub-dial
        for t in range(12):
            ang = math.radians(135 + t * (270 / 11))
            t1, t2 = 43 * SS, 47 * SS
            draw.line(
                [(cx + math.cos(ang) * t1, cy + math.sin(ang) * t1),
                 (cx + math.cos(ang) * t2, cy + math.sin(ang) * t2)],
                fill=(100, 116, 139, 140),
                width=int(1.2 * SS),
            )
        f_sub = ImageFont.truetype(FONT_BOLD, 14 * SS)
        draw.text((cx, cy + 26 * SS), label, font=f_sub, fill=accent, anchor="mm")

    # 6 o'clock Date & Day Window
    wx1, wy1, wx2, wy2 = 180 * SS, 318 * SS, 286 * SS, 382 * SS
    draw.rounded_rectangle(
        [wx1, wy1, wx2, wy2],
        radius=12 * SS,
        fill=(7, 10, 15, 225),
        outline=(64, 76, 94, 210),
        width=int(1.5 * SS),
    )

    # Dial Branding
    f_brand = ImageFont.truetype(FONT_BOLD, 20 * SS)
    f_subbrand = ImageFont.truetype(FONT_BOLD, 13 * SS)
    draw.text((HC, 142 * SS), "K R O N O", font=f_brand, fill=(226, 232, 240, 235), anchor="mm")
    draw.text((HC, 164 * SS), "ORBITAL · GPS", font=f_subbrand, fill=(100, 116, 139, 225), anchor="mm")

    # Small battery label neatly below the 12 o'clock baton & percentage
    f_bat = ImageFont.truetype(FONT_BOLD, 13 * SS)
    draw.text((HC, 108 * SS), "PWR", font=f_bat, fill=(52, 211, 153, 220), anchor="mm")

    return img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)


def render_hand(
    w: int,
    h: int,
    pivot_x: int,
    pivot_y: int,
    kind: str,
) -> Image.Image:
    """Render supersampled analog clock hand pointing straight up (12 o'clock)."""
    hw, hh = w * SS, h * SS
    px, py = pivot_x * SS, pivot_y * SS
    img = Image.new("RGBA", (hw, hh), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img, "RGBA")

    if kind == "hour":
        # Faceted Dauphine titanium hour hand
        tip = 10 * SS
        left = px - 12 * SS
        right = px + 12 * SS
        tail = py + 18 * SS
        draw.polygon([(px, tip), (left, py - 12 * SS), (px, tail), (right, py - 12 * SS)], fill=(205, 214, 228, 255))
        # Dark right facet for 3D chamfered look
        draw.polygon([(px, tip), (px, tail), (right, py - 12 * SS)], fill=(138, 150, 168, 255))
        # Luminous center inlay
        draw.line([(px, 34 * SS), (px, py - 24 * SS)], fill=(186, 230, 253, 255), width=int(4.2 * SS))
        draw.ellipse([px - 9 * SS, py - 9 * SS, px + 9 * SS, py + 9 * SS], fill=(220, 228, 240, 255))
    elif kind == "min":
        tip = 8 * SS
        left = px - 9 * SS
        right = px + 9 * SS
        tail = py + 20 * SS
        draw.polygon([(px, tip), (left, py - 14 * SS), (px, tail), (right, py - 14 * SS)], fill=(235, 241, 250, 255))
        draw.polygon([(px, tip), (px, tail), (right, py - 14 * SS)], fill=(158, 172, 192, 255))
        draw.line([(px, 30 * SS), (px, py - 26 * SS)], fill=(186, 230, 253, 255), width=int(3.2 * SS))
        draw.ellipse([px - 7 * SS, py - 7 * SS, px + 7 * SS, py + 7 * SS], fill=(230, 236, 245, 255))
    elif kind == "sec":
        # Aerospace signal-vermilion needle + circular counterbalance
        col = (255, 69, 58, 255)
        draw.line([(px, 12 * SS), (px, py + 30 * SS)], fill=col, width=int(3.0 * SS))
        draw.ellipse([px - 7 * SS, py + 22 * SS, px + 7 * SS, py + 36 * SS], fill=(10, 12, 16, 255), outline=col, width=int(2.6 * SS))
        # Brushed center cap
        draw.ellipse([px - 6 * SS, py - 6 * SS, px + 6 * SS, py + 6 * SS], fill=(235, 240, 248, 255), outline=col, width=int(2.0 * SS))
        draw.ellipse([px - 2.2 * SS, py - 2.2 * SS, px + 2.2 * SS, py + 2.2 * SS], fill=(15, 20, 28, 255))
    elif kind == "fade_hour":
        tip = 12 * SS
        left = px - 10 * SS
        right = px + 10 * SS
        draw.polygon([(px, tip), (left, py - 10 * SS), (px, py + 6 * SS), (right, py - 10 * SS)], outline=(125, 211, 252, 220), width=int(3.0 * SS))
    elif kind == "fade_min":
        tip = 10 * SS
        left = px - 7 * SS
        right = px + 7 * SS
        draw.polygon([(px, tip), (left, py - 12 * SS), (px, py + 6 * SS), (right, py - 12 * SS)], outline=(125, 211, 252, 220), width=int(2.6 * SS))

    return img.resize((w, h), Image.Resampling.LANCZOS)


def render_digits(out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    w, h = 18, 26
    font = ImageFont.truetype(FONT_BOLD, 21 * SS)
    chars = [str(i) for i in range(10)] + ["%"]
    for idx, ch in enumerate(chars):
        img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
        draw = ImageDraw.Draw(img, "RGBA")
        draw.text((w * SS / 2, h * SS / 2 + 1 * SS), ch, font=font, fill=(241, 245, 249, 255), anchor="mm")
        img.resize((w, h), Image.Resampling.LANCZOS).save(out_dir / f"Num_{idx}_8888.png")


def render_weekdays(out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    w, h = 70, 24
    font = ImageFont.truetype(FONT_BOLD, 17 * SS)
    days = ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"]
    for idx, day in enumerate(days):
        img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
        draw = ImageDraw.Draw(img, "RGBA")
        col = (255, 110, 96, 255) if idx >= 5 else (148, 163, 184, 255)
        draw.text((w * SS / 2, h * SS / 2), day, font=font, fill=col, anchor="mm")
        img.resize((w, h), Image.Resampling.LANCZOS).save(out_dir / f"Week_{idx}_8888.png")


def paste_rotated(
    base: Image.Image,
    hand: Image.Image,
    pivot_x: int,
    pivot_y: int,
    angle_deg: float,
) -> None:
    """Paste hand onto base rotated clockwise by angle_deg around (pivot_x, pivot_y)."""
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    canvas.paste(hand, (CENTER - pivot_x, CENTER - pivot_y), hand)
    rot = canvas.rotate(-angle_deg, resample=Image.Resampling.BICUBIC, center=(CENTER, CENTER))
    base.alpha_composite(rot)


def render_preview(
    bg: Image.Image,
    hour_h: Image.Image,
    min_h: Image.Image,
    sec_h: Image.Image,
) -> Image.Image:
    comp = bg.convert("RGBA")
    draw = ImageDraw.Draw(comp, "RGBA")

    # Simulate live vector arcs in preview (battery 88%, steps 72%, kcal 58%)
    draw.arc([14, 14, 452, 452], start=235, end=305, fill=(19, 38, 32, 255), width=6)
    draw.arc([14, 14, 452, 452], start=235, end=297, fill=(52, 211, 153, 255), width=6)

    draw.arc([67, 175, 183, 291], start=135, end=405, fill=(16, 32, 48, 255), width=6)
    draw.arc([67, 175, 183, 291], start=135, end=330, fill=(56, 189, 248, 255), width=6)

    draw.arc([283, 175, 399, 291], start=135, end=405, fill=(41, 24, 14, 255), width=6)
    draw.arc([283, 175, 399, 291], start=135, end=292, fill=(251, 146, 60, 255), width=6)

    # Sample values in preview
    f_val = ImageFont.truetype(FONT_BOLD, 21)
    f_bat = ImageFont.truetype(FONT_BOLD, 19)
    f_sm = ImageFont.truetype(FONT_BOLD, 17)
    draw.text((233, 88), "88%", font=f_bat, fill=(241, 245, 249, 255), anchor="mm")
    draw.text((125, 231), "6420", font=f_val, fill=(241, 245, 249, 255), anchor="mm")
    draw.text((341, 231), "418", font=f_val, fill=(241, 245, 249, 255), anchor="mm")
    draw.text((233, 338), "21", font=f_val, fill=(241, 245, 249, 255), anchor="mm")
    draw.text((233, 365), "MON", font=f_sm, fill=(148, 163, 184, 255), anchor="mm")

    # Classic watch photography 10:10:36
    paste_rotated(comp, hour_h, 18, 132, 305.0)
    paste_rotated(comp, min_h, 15, 182, 60.0)
    paste_rotated(comp, sec_h, 12, 196, 216.0)

    # Circular mask for preview thumbnail
    mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(mask).ellipse([1, 1, SIZE - 2, SIZE - 2], fill=255)
    out = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    out.paste(comp, (0, 0), mask)
    return out


def main() -> None:
    FW_DIR.mkdir(parents=True, exist_ok=True)

    bg = render_background()
    bg.save(FW_DIR / "BG_0565.bmp", format="BMP")

    hour_h = render_hand(36, 154, 18, 132, "hour")
    min_h = render_hand(30, 204, 15, 182, "min")
    sec_h = render_hand(24, 238, 12, 196, "sec")
    fade_hour_h = render_hand(36, 154, 18, 132, "fade_hour")
    fade_min_h = render_hand(30, 204, 15, 182, "fade_min")

    hour_h.save(FW_DIR / "Hours_8888.png")
    min_h.save(FW_DIR / "Minutes_8888.png")
    sec_h.save(FW_DIR / "Seconds_8888.png")
    fade_hour_h.save(FW_DIR / "Fade_Hours_8888.png")
    fade_min_h.save(FW_DIR / "Fade_Minutes_8888.png")

    render_digits(FW_DIR / "Num")
    render_weekdays(FW_DIR / "Week")

    preview = render_preview(bg, hour_h, min_h, sec_h)
    preview.save(OUT_DIR / "preview.png")

    # Watch switcher preview BMP (260x260 opaque RGB)
    prev_rgb = Image.new("RGB", (SIZE, SIZE), (0, 0, 0))
    prev_rgb.paste(preview, (0, 0), preview)
    prev_rgb.resize((256, 256), Image.Resampling.LANCZOS).save(FW_DIR / "preview_0565.bmp", format="BMP")

    dial_json = {
        "frame_version": 1,
        "dial_version": 1,
        "name": DIAL_NAME,
        "preview": "preview_0565.bmp",
        "dial_type": 2,
        "resolution_ratio": "466x466",
        "platform": "ats3085s",
        "size": 120,
        "describe_name": "Krono Orbital",
        "enable_pic_compress": 0,
        "item": [
            {
                "widget": "icon",
                "type": "background",
                "x": 0,
                "y": 0,
                "w": 466,
                "h": 466,
                "picture": "BG_0565.bmp",
            },
            {
                "widget": "arc",
                "type": "battery",
                "x": 14,
                "y": 14,
                "w": 438,
                "h": 438,
                "start_angle": 235,
                "end_angle": 305,
                "fgcolor": "#34D399",
                "bgcolor": "#132620",
                "radius": 6,
                "arc_width": 6,
                "mode": 0,
            },
            {
                "widget": "arc",
                "type": "step",
                "x": 67,
                "y": 175,
                "w": 116,
                "h": 116,
                "start_angle": 135,
                "end_angle": 405,
                "fgcolor": "#38BDF8",
                "bgcolor": "#102030",
                "radius": 6,
                "arc_width": 6,
                "mode": 0,
            },
            {
                "widget": "arc",
                "type": "calorie",
                "x": 283,
                "y": 175,
                "w": 116,
                "h": 116,
                "start_angle": 135,
                "end_angle": 405,
                "fgcolor": "#FB923C",
                "bgcolor": "#29180E",
                "radius": 6,
                "arc_width": 6,
                "mode": 0,
            },
            {
                "widget": "text",
                "type": "battery",
                "x": 196,
                "y": 75,
                "w": 74,
                "h": 26,
                "fontnum": 11,
                "font": "Num",
                "unit_count": 10,
                "enable_font": 0,
                "align": "center",
            },
            {
                "widget": "text",
                "type": "step",
                "x": 77,
                "y": 218,
                "w": 96,
                "h": 26,
                "fontnum": 10,
                "font": "Num",
                "min_numwidth": 1,
                "enable_font": 0,
                "align": "center",
            },
            {
                "widget": "text",
                "type": "calorie",
                "x": 293,
                "y": 218,
                "w": 96,
                "h": 26,
                "fontnum": 10,
                "font": "Num",
                "min_numwidth": 1,
                "enable_font": 0,
                "align": "center",
            },
            {
                "widget": "text",
                "type": "day",
                "x": 211,
                "y": 325,
                "w": 44,
                "h": 26,
                "fontnum": 10,
                "font": "Num",
                "min_numwidth": 2,
                "enable_font": 0,
                "align": "center",
            },
            {
                "widget": "array",
                "type": "week",
                "x": 198,
                "y": 353,
                "w": 70,
                "h": 24,
                "count": 7,
                "array_img": "Week",
            },
            {
                "widget": "pointer",
                "type": "hour",
                "x": 215,
                "y": 101,
                "w": 466,
                "h": 466,
                "picture": "Hours_8888.png",
                "rotation": 305,
                "centerx": 18,
                "centery": 132,
                "start_angle": 0,
                "end_angle": 360,
                "start_value": 0,
                "end_value": 360,
            },
            {
                "widget": "pointer",
                "type": "min",
                "x": 218,
                "y": 51,
                "w": 466,
                "h": 466,
                "picture": "Minutes_8888.png",
                "rotation": 60,
                "centerx": 15,
                "centery": 182,
                "start_angle": 0,
                "end_angle": 360,
                "start_value": 0,
                "end_value": 360,
            },
            {
                "widget": "pointer",
                "type": "second",
                "x": 221,
                "y": 37,
                "w": 466,
                "h": 466,
                "picture": "Seconds_8888.png",
                "rotation": 216,
                "centerx": 12,
                "centery": 196,
                "start_angle": 0,
                "end_angle": 360,
                "start_value": 0,
                "end_value": 360,
            },
        ],
        "fade_item": [
            {
                "widget": "pointer",
                "type": "hour",
                "x": 215,
                "y": 101,
                "w": 466,
                "h": 466,
                "picture": "Fade_Hours_8888.png",
                "rotation": 305,
                "centerx": 18,
                "centery": 132,
                "start_angle": 0,
                "end_angle": 360,
                "start_value": 0,
                "end_value": 360,
            },
            {
                "widget": "pointer",
                "type": "min",
                "x": 218,
                "y": 51,
                "w": 466,
                "h": 466,
                "picture": "Fade_Minutes_8888.png",
                "rotation": 60,
                "centerx": 15,
                "centery": 182,
                "start_angle": 0,
                "end_angle": 360,
                "start_value": 0,
                "end_value": 360,
            },
        ],
    }

    file_json = {
        "item": [
            {"name": "Num", "format": "png"},
            {"name": "Week", "format": "png"},
        ],
        "fade_item": [],
    }

    (FW_DIR / "dial.json").write_text(json.dumps(dial_json, indent=2), encoding="utf-8")
    (FW_DIR / "file.json").write_text(json.dumps(file_json, indent=2), encoding="utf-8")

    zip_path = OUT_DIR / f"{DIAL_NAME}.zip"
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for p in sorted(FW_DIR.rglob("*")):
            if p.is_file():
                rel = p.relative_to(OUT_DIR / "extracted")
                zf.write(p, arcname=str(rel))

    print(f"Built {zip_path} ({zip_path.stat().st_size} bytes)")
    print(f"Preview: {OUT_DIR / 'preview.png'}")


if __name__ == "__main__":
    main()
