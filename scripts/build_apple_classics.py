#!/usr/bin/env python3
"""Procedural generator for 8 Apple watchOS-inspired classic watch faces:

1. Krono Flow         (Krono_Flow_01)        - Liquid glass aurora + giant stacked time
2. Krono Flux         (Krono_Flux_01)        - Split rising color-field + figure-ground flip time
3. Krono Classic Mouse (Krono_Mickey_01)     - Retro cartoon mouse with gloved-arm hands
4. Krono Polka Mouse  (Krono_Minnie_01)      - Retro polka-bow mouse with gloved-arm hands
5. Krono Numerals Duo (Krono_NumDuo_01)      - Giant solid hour + hollow outline minute
6. Krono Numerals Mono (Krono_NumMono_01)    - Massive single hour numeral + analog hands
7. Krono Typograph    (Krono_Typograph_01)   - Editorial serif dial on midnight indigo
8. Krono Unity Lights (Krono_UnityLights_01) - Volumetric Pan-African red/green light rays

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
from PIL import Image, ImageDraw, ImageFilter, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
CUSTOM_ROOT = REPO_ROOT / "watchfaces" / "custom"

SIZE = 466
CENTER = 233
SS = 4
HI = SIZE * SS
HC = CENTER * SS

FONT_BOLD = "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf"
FONT_HEAVY = "/usr/share/fonts/TTF/FiraSans-Heavy.ttf"
FONT_EXTRABOLD = "/usr/share/fonts/TTF/FiraSans-ExtraBold.ttf"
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
    include_pct: bool = False,
    hollow: bool = False,
    outline_px: int = 12,
) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    font = ImageFont.truetype(font_path, font_size * SS)
    chars = [str(i) for i in range(10)] + (["%"] if include_pct else [])
    for idx, ch in enumerate(chars):
        img = Image.new("RGBA", (w * SS, h * SS), (0, 0, 0, 0))
        if hollow:
            mask = Image.new("L", (w * SS, h * SS), 0)
            ImageDraw.Draw(mask).text((w * SS / 2, h * SS / 2), ch, font=font, fill=255, anchor="mm")
            k = outline_px | 1
            outer = mask.filter(ImageFilter.MaxFilter(k))
            inner = mask.filter(ImageFilter.MinFilter(max(3, (outline_px // 2) | 1)))
            ring = np.clip(np.asarray(outer, dtype=np.float32) - np.asarray(inner, dtype=np.float32), 0, 255)
            ring = np.where(ring < 12, 0, ring).astype(np.uint8)
            rgba = np.zeros((h * SS, w * SS, 4), dtype=np.uint8)
            rgba[:, :, 0] = color[0]
            rgba[:, :, 1] = color[1]
            rgba[:, :, 2] = color[2]
            rgba[:, :, 3] = ring
            img = Image.fromarray(rgba, "RGBA")
        else:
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
    prev_rgb.resize((260, 260), Image.Resampling.LANCZOS).save(fw_dir / "preview_0565.bmp", format="BMP")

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


# ── 1. Krono Flow (True 3D Refractive Liquid Glass Numerals) ──────────────────

def _bilinear_rgb(src: np.ndarray, x: np.ndarray, y: np.ndarray) -> np.ndarray:
    """Vectorized bilinear sample of an HxWx3 float32 image."""
    h, w, _ = src.shape
    xc = np.clip(x, 0.0, w - 1.001)
    yc = np.clip(y, 0.0, h - 1.001)
    x0 = np.floor(xc).astype(np.int32)
    y0 = np.floor(yc).astype(np.int32)
    x1 = np.clip(x0 + 1, 0, w - 1)
    y1 = np.clip(y0 + 1, 0, h - 1)
    dx = (xc - x0)[:, :, None]
    dy = (yc - y0)[:, :, None]
    return (
        src[y0, x0] * (1.0 - dx) * (1.0 - dy)
        + src[y0, x1] * dx * (1.0 - dy)
        + src[y1, x0] * (1.0 - dx) * dy
        + src[y1, x1] * dx * dy
    )


def _render_liquid_glass_digit(
    ch: str,
    bg_hi: np.ndarray,
    qx: int,
    qy: int,
    w: int,
    h: int,
    font_hi: ImageFont.FreeTypeFont,
) -> Image.Image:
    """Render a single position-aware 3D refractive Liquid Glass numeral.

    Refracts the exact swirling fluid patch behind (qx, qy) with RGB chromatic
    dispersion, Fresnel glowing bevel rims, dual studio specular highlights,
    a crisp wet-edge caustic rim, and a soft floating drop shadow.
    """
    ss = 2
    sw, sh = w * ss, h * ss
    sx0, sy0 = qx * ss, qy * ss

    # Crisp base glyph alpha mask
    mask_img = Image.new("L", (sw, sh), 0)
    ImageDraw.Draw(mask_img).text((sw / 2, sh / 2), ch, font=font_hi, fill=255, anchor="mm")
    m_raw = np.asarray(mask_img, dtype=np.float32) / 255.0

    # Pillowy multi-radius 3D glass lens heightmap
    b1 = np.asarray(mask_img.filter(ImageFilter.GaussianBlur(radius=3.5)), dtype=np.float32) / 255.0
    b2 = np.asarray(mask_img.filter(ImageFilter.GaussianBlur(radius=10.0)), dtype=np.float32) / 255.0
    b3 = np.asarray(mask_img.filter(ImageFilter.GaussianBlur(radius=22.0)), dtype=np.float32) / 255.0
    height = (0.34 * b1 + 0.42 * b2 + 0.24 * b3) * m_raw

    # Surface normals from height gradient
    gy, gx = np.gradient(height)
    strength = 18.0
    nx = -gx * strength
    ny = -gy * strength
    nz = np.ones_like(nx)
    nlen = np.sqrt(nx * nx + ny * ny + nz * nz) + 1e-6
    nx /= nlen
    ny /= nlen
    nz /= nlen

    # Global coords in bg_hi for exact optical refraction
    yy_l, xx_l = np.mgrid[0:sh, 0:sw].astype(np.float32)
    gx_bg = xx_l + sx0
    gy_bg = yy_l + sy0

    # Chromatic dispersion refraction (R/G/B bend differently through crystal)
    r_samp = _bilinear_rgb(bg_hi, gx_bg - nx * 46.0, gy_bg - ny * 46.0)[:, :, 0]
    g_samp = _bilinear_rgb(bg_hi, gx_bg - nx * 36.0, gy_bg - ny * 36.0)[:, :, 1]
    b_samp = _bilinear_rgb(bg_hi, gx_bg - nx * 26.0, gy_bg - ny * 26.0)[:, :, 2]
    refr = np.stack([r_samp, g_samp, b_samp], axis=-1)

    # Brighten & subtly tint toward ice-crystal like Apple Liquid Glass
    glass = refr * 1.28 + 20.0

    # Fresnel glowing bevel rim
    fresnel = np.power(np.clip(1.0 - nz, 0.0, 1.0), 1.9)
    glass += fresnel[:, :, None] * np.array([210.0, 232.0, 255.0], dtype=np.float32)

    # Dual studio specular highlights (upper-left key light + lower-right bounce)
    def _spec(lx: float, ly: float, lz: float, power: float, gain: float) -> np.ndarray:
        ll = math.sqrt(lx * lx + ly * ly + lz * lz)
        lx, ly, lz = lx / ll, ly / ll, lz / ll
        # Half-vector with view (0, 0, 1)
        hx, hy, hz = lx, ly, lz + 1.0
        hl = math.sqrt(hx * hx + hy * hy + hz * hz)
        ndh = np.clip((nx * hx + ny * hy + nz * hz) / hl, 0.0, 1.0)
        return np.power(ndh, power) * gain

    spec1 = _spec(-0.55, -0.65, 0.52, 34.0, 245.0)
    spec2 = _spec(0.50, 0.60, 0.45, 16.0, 115.0)
    glass += (spec1 + spec2)[:, :, None]

    # Internal wet-edge caustic stroke right along the perimeter
    eroded = np.asarray(mask_img.filter(ImageFilter.MinFilter(5)), dtype=np.float32) / 255.0
    rim_line = np.clip(m_raw - eroded, 0.0, 1.0)
    glass = glass * (1.0 - rim_line[:, :, None] * 0.72) + 255.0 * rim_line[:, :, None] * 0.72

    glass = np.clip(glass, 0.0, 255.0)

    # Soft floating drop shadow underneath the glass numeral
    sh_img = Image.new("L", (sw, sh), 0)
    sh_img.paste(mask_img, (4 * ss, 8 * ss))
    sh_blur = np.asarray(sh_img.filter(ImageFilter.GaussianBlur(radius=9.0)), dtype=np.float32) / 255.0
    sh_a = np.clip(sh_blur * 0.44 * (1.0 - m_raw), 0.0, 1.0)

    # Alpha-composite glass over shadow
    fg_a = np.clip(m_raw * 0.96, 0.0, 1.0)
    out_a = fg_a + sh_a * (1.0 - fg_a)
    safe_a = np.maximum(out_a, 1e-5)
    out_rgb = (glass * fg_a[:, :, None]) / safe_a[:, :, None]

    rgba = np.zeros((sh, sw, 4), dtype=np.uint8)
    rgba[:, :, :3] = np.clip(out_rgb, 0, 255).astype(np.uint8)
    rgba[:, :, 3] = np.clip(out_a * 255.0, 0, 255).astype(np.uint8)
    return Image.fromarray(rgba, "RGBA").resize((w, h), Image.Resampling.LANCZOS)


def build_flow() -> dict[str, Any]:
    ss = 2
    hi = SIZE * ss
    hc = CENTER * ss
    yy, xx = np.mgrid[0:hi, 0:hi].astype(np.float32)
    nx = (xx - hc) / hc
    ny = (yy - hc) / hc
    r = np.sqrt(nx * nx + ny * ny)

    # Deep obsidian-navy troughs + vivid swirling iridescent ribbons for refraction
    wx = nx + 0.48 * np.sin(ny * 2.8 + 0.4) + 0.24 * np.cos(nx * 3.7 - ny * 2.3)
    wy = ny + 0.48 * np.cos(nx * 2.5 - 0.5) + 0.24 * np.sin(ny * 3.4 + nx * 2.2)
    ribbon1 = np.power(0.5 + 0.5 * np.sin(wx * 4.2 + wy * 2.6 + 0.4), 2.2)
    ribbon2 = np.power(0.5 + 0.5 * np.cos(wy * 3.9 - wx * 3.1 + 1.1), 2.0)
    ribbon3 = np.power(0.5 + 0.5 * np.sin((wx - wy) * 5.0 + 1.8 * np.sin(wx * 2.1 + wy * 1.9)), 3.2)

    bg_hi = np.zeros((hi, hi, 3), dtype=np.float32)
    # Rich cobalt / cyan / magenta / amber liquid ribbons against deep indigo
    bg_hi[:, :, 0] = 10 + 195 * ribbon1 * (0.85 - 0.4 * ribbon2) + 120 * ribbon3
    bg_hi[:, :, 1] = 16 + 200 * ribbon2 * (0.55 + 0.45 * ribbon1) + 55 * ribbon3
    bg_hi[:, :, 2] = 42 + 210 * np.clip(0.65 * ribbon2 + 0.55 * (1.0 - ribbon1), 0, 1) + 65 * ribbon3
    bg_hi = np.clip(bg_hi, 0.0, 255.0)
    # Subtle outer vignette inside bezel
    vign = np.clip(1.08 - r * r * 0.32, 0.65, 1.0)
    bg_hi *= vign[:, :, None]
    bg_hi[r > 0.992] = 0.0

    bg = Image.fromarray(bg_hi.astype(np.uint8), "RGB").resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    out_dir = CUSTOM_ROOT / "Krono_Flow_01"
    fw_dir = out_dir / "extracted" / "firmware"
    if out_dir.exists():
        shutil.rmtree(out_dir)
    fw_dir.mkdir(parents=True, exist_ok=True)
    bg.save(fw_dir / "BG_0565.bmp", format="BMP")

    slots: list[tuple[str, int, int, int, int, int]] = [
        ("hourhi", 91, 54, 140, 174, 3),
        ("hourlo", 235, 54, 140, 174, 10),
        ("minhi", 91, 238, 140, 174, 6),
        ("minlo", 235, 238, 140, 174, 10),
    ]
    font_hi = ImageFont.truetype(FONT_HEAVY, 162 * ss)
    prev_digits = {"hourhi": 1, "hourlo": 0, "minhi": 0, "minlo": 9}
    prev_sprites: dict[str, Image.Image] = {}

    items: list[dict[str, Any]] = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
    ]
    fade_items: list[dict[str, Any]] = []
    folders: list[str] = []

    for q_idx, (q_name, qx, qy, qw, qh, count) in enumerate(slots):
        q_dir = fw_dir / q_name
        q_dir.mkdir(parents=True, exist_ok=True)
        for d in range(count):
            sp = _render_liquid_glass_digit(str(d), bg_hi, qx, qy, qw, qh, font_hi)
            sp.save(q_dir / f"{q_name}_{d}_8888.png")
            if d == prev_digits[q_name]:
                prev_sprites[q_name] = sp
        items.append({
            "widget": "text",
            "type": q_name,
            "serial_number": 7 + q_idx,
            "x": qx,
            "y": qy,
            "w": qw,
            "h": qh,
            "fontnum": count,
            "font": q_name,
            "enable_font": 0,
            "align": "center",
        })
        fade_items.append({
            "widget": "text",
            "type": q_name,
            "serial_number": 7 + q_idx,
            "x": qx,
            "y": qy,
            "w": qw,
            "h": qh,
            "fontnum": count,
            "font": q_name,
            "enable_font": 0,
            "display_opa": 35,
            "align": "center",
        })
        folders.append(q_name)

    prev = bg.convert("RGBA")
    for q_name, qx, qy, _, _, _ in slots:
        prev.alpha_composite(prev_sprites[q_name], (qx, qy))
    prev = circular_mask(prev)
    prev.save(out_dir / "preview.png")

    prev_rgb = Image.new("RGB", (SIZE, SIZE), (0, 0, 0))
    prev_rgb.paste(prev, (0, 0), prev)
    prev_rgb.resize((260, 260), Image.Resampling.LANCZOS).save(fw_dir / "preview_0565.bmp", format="BMP")

    dial_json = {
        "frame_version": 1,
        "dial_version": 1,
        "name": "Krono_Flow_01",
        "preview": "preview_0565.bmp",
        "dial_type": 1,
        "resolution_ratio": "466x466",
        "platform": "ats3085s",
        "size": 240,
        "describe_name": "Krono Flow",
        "enable_pic_compress": 0,
        "item": items,
        "fade_item": fade_items,
    }
    file_json = {
        "item": [{"name": n, "format": "png"} for n in folders],
        "fade_item": [],
    }
    (fw_dir / "dial.json").write_text(json.dumps(dial_json, indent=2), encoding="utf-8")
    (fw_dir / "file.json").write_text(json.dumps(file_json, indent=2), encoding="utf-8")

    zip_path = out_dir / "Krono_Flow_01.zip"
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for p in sorted(fw_dir.rglob("*")):
            if p.is_file():
                zf.write(p, arcname=str(p.relative_to(out_dir / "extracted")))

    sz = zip_path.stat().st_size
    kb = max(40, sz // 1024)
    print(f"  Built {'Krono Flow':22s} -> {zip_path.name} ({kb} KB, {sz} bytes)")
    return {"name": "Krono Flow", "fileName": "Krono_Flow_01", "type": 1, "kb": kb, "sz": sz, "_preview": prev}


# ── 2. Krono Flux (Split Rising Color-Field + Figure-Ground Flip) ─────────────

def build_flux() -> dict[str, Any]:
    _, yy, r, _ = radial_coords()
    hy = HI * 0.495
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    upper = yy < hy
    lower = ~upper
    # Upper deep obsidian with subtle warm tint near horizon
    glow = np.exp(-((yy - hy) / (HI * 0.08)) ** 2)
    rgb[upper, 0] = 10 + 48 * glow[upper]
    rgb[upper, 1] = 11 + 14 * glow[upper]
    rgb[upper, 2] = 14 + 6 * glow[upper]
    # Lower vibrant rising tangerine-coral color field
    t_low = np.clip((yy - hy) / (HI - hy), 0, 1)
    rgb[lower, 0] = 255
    rgb[lower, 1] = 88 - 22 * t_low[lower]
    rgb[lower, 2] = 44 - 18 * t_low[lower]
    # Crisp glowing divider line
    rgb[r > 0.992] = 0
    bg = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB").resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    fh = ImageFont.truetype(FONT_COMP_HEAVY, 152)
    pd.text((233, 134), "10", font=fh, fill=(255, 248, 240, 255), anchor="mm")
    pd.text((233, 330), "09", font=fh, fill=(10, 11, 14, 255), anchor="mm")

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 92, 154, 152, (255, 248, 240, 255), font_path=FONT_COMP_HEAVY)
        render_digits(fw / "Mn", "Mn", 92, 154, 152, (10, 11, 14, 255), font_path=FONT_COMP_HEAVY)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "text", "type": "hour", "x": 141, "y": 57, "w": 184, "h": 154, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 141, "y": 253, "w": 184, "h": 154, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 141, "y": 57, "w": 184, "h": 154, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 141, "y": 253, "w": 184, "h": 154, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    return package_face("Krono_Flux_01", "Krono Flux", 1, bg, prev, items, fade, ["Hr", "Mn"], ["Hr", "Mn"], assets)


# ── Shared Cartoon Mouse Character Drawing Helpers ────────────────────────────

def draw_gloved_arm_hand(w: int, h: int, px: int, py: int, *, sleeve_w: float, glove_scale: float) -> Image.Image:
    """Classic retro cartoon white-gloved arm pointing straight up (12 o'clock)."""
    def _draw(dr: ImageDraw.ImageDraw, cx: int, cy: int):
        sw = sleeve_w * SS
        # Black arm sleeve from pivot upward to glove cuff
        cuff_y = int(48 * glove_scale * SS)
        dr.rounded_rectangle([cx - sw, cuff_y, cx + sw, cy + 12 * SS], radius=sw, fill=(16, 16, 20, 255), outline=(240, 240, 245, 255), width=int(2.0 * SS))
        # White glove cuff
        cw = sw * 1.65
        dr.rounded_rectangle([cx - cw, cuff_y - 12 * SS, cx + cw, cuff_y + 10 * SS], radius=8 * SS, fill=(252, 252, 252, 255), outline=(18, 18, 22, 255), width=int(2.2 * SS))
        # White palm
        pr = cw * 1.25
        palm_cy = cuff_y - 22 * SS
        dr.ellipse([cx - pr, palm_cy - pr * 0.85, cx + pr, palm_cy + pr * 0.85], fill=(255, 255, 255, 255), outline=(18, 18, 22, 255), width=int(2.2 * SS))
        # Pointing index finger straight up
        fw = 6.2 * glove_scale * SS
        dr.rounded_rectangle([cx - fw, 8 * SS, cx + fw, palm_cy], radius=fw, fill=(255, 255, 255, 255), outline=(18, 18, 22, 255), width=int(2.2 * SS))
        # Side thumb stub
        dr.ellipse([cx - pr - 8 * SS, palm_cy - 6 * SS, cx - pr + 8 * SS, palm_cy + 12 * SS], fill=(255, 255, 255, 255), outline=(18, 18, 22, 255), width=int(2.0 * SS))
        # Classic 3 knuckle lines on back of glove
        for off in (-6, 0, 6):
            ox = cx + off * glove_scale * SS
            dr.line([(ox, palm_cy + 1 * SS), (ox, palm_cy + 11 * SS)], fill=(20, 20, 24, 255), width=int(1.8 * SS))
        # Center pivot cap
        dr.ellipse([cx - 8 * SS, cy - 8 * SS, cx + 8 * SS, cy + 8 * SS], fill=(245, 245, 248, 255), outline=(18, 18, 22, 255), width=int(2.0 * SS))

    return make_hand(w, h, px, py, _draw)


def draw_mouse_character(d: ImageDraw.ImageDraw, *, is_minnie: bool) -> None:
    """Charming retro 1930s cartoon mouse centered around (HC, HC)."""
    s = SS
    cx, cy = HC, HC
    black = (14, 14, 18, 255)
    cream = (252, 232, 204, 255)
    red = (229, 36, 48, 255)
    yellow = (250, 204, 21, 255)
    white = (255, 255, 255, 255)
    outline = (240, 240, 246, 220)

    # Yellow shoes at bottom
    d.ellipse([(233 - 48) * s, (233 + 82) * s, (233 - 4) * s, (233 + 118) * s], fill=yellow, outline=black, width=int(2.5 * s))
    d.ellipse([(233 + 4) * s, (233 + 82) * s, (233 + 48) * s, (233 + 118) * s], fill=yellow, outline=black, width=int(2.5 * s))
    # Legs
    d.rectangle([(233 - 26) * s, (233 + 48) * s, (233 - 10) * s, (233 + 88) * s], fill=black)
    d.rectangle([(233 + 10) * s, (233 + 48) * s, (233 + 26) * s, (233 + 88) * s], fill=black)

    # Torso / shorts / polka-dot skirt
    if is_minnie:
        d.polygon([
            ((233 - 24) * s, (233 + 6) * s),
            ((233 + 24) * s, (233 + 6) * s),
            ((233 + 56) * s, (233 + 60) * s),
            ((233 - 56) * s, (233 + 60) * s),
        ], fill=red, outline=black, width=int(2.4 * s))
        # Cute white polka dots on skirt
        for dx, dy in [(-24, 30), (0, 24), (24, 30), (-36, 48), (-12, 46), (12, 46), (36, 48)]:
            d.ellipse([(233 + dx - 5) * s, (233 + dy - 5) * s, (233 + dx + 5) * s, (233 + dy + 5) * s], fill=white)
        # Black upper bodice
        d.ellipse([(233 - 26) * s, (233 - 18) * s, (233 + 26) * s, (233 + 20) * s], fill=black, outline=outline, width=int(1.6 * s))
    else:
        # Classic red shorts with two yellow oval buttons
        d.ellipse([(233 - 34) * s, (233 + 14) * s, (233 + 34) * s, (233 + 64) * s], fill=red, outline=black, width=int(2.5 * s))
        d.ellipse([(233 - 20) * s, (233 + 24) * s, (233 - 8) * s, (233 + 44) * s], fill=yellow, outline=black, width=int(1.6 * s))
        d.ellipse([(233 + 8) * s, (233 + 24) * s, (233 + 20) * s, (233 + 44) * s], fill=yellow, outline=black, width=int(1.6 * s))
        # Black torso
        d.ellipse([(233 - 27) * s, (233 - 18) * s, (233 + 27) * s, (233 + 26) * s], fill=black, outline=outline, width=int(1.6 * s))

    # Big round ears
    d.ellipse([(233 - 76) * s, (233 - 134) * s, (233 - 18) * s, (233 - 76) * s], fill=black, outline=outline, width=int(2.2 * s))
    d.ellipse([(233 + 18) * s, (233 - 134) * s, (233 + 76) * s, (233 - 76) * s], fill=black, outline=outline, width=int(2.2 * s))

    # Head base
    d.ellipse([(233 - 48) * s, (233 - 96) * s, (233 + 48) * s, (233 - 2) * s], fill=black, outline=outline, width=int(2.2 * s))

    # Cream face mask (two brow arches + wide cheeks)
    d.ellipse([(233 - 28) * s, (233 - 78) * s, (233 + 2) * s, (233 - 28) * s], fill=cream)
    d.ellipse([(233 - 2) * s, (233 - 78) * s, (233 + 28) * s, (233 - 28) * s], fill=cream)
    d.ellipse([(233 - 40) * s, (233 - 52) * s, (233 + 40) * s, (233 - 4) * s], fill=cream)

    # Eyes
    for side in (-1, 1):
        ex = (233 + side * 12) * s
        ey = (233 - 56) * s
        d.ellipse([ex - 8 * s, ey - 16 * s, ex + 8 * s, ey + 10 * s], fill=white, outline=black, width=int(1.8 * s))
        d.ellipse([ex - 4.5 * s, ey - 6 * s, ex + 4.5 * s, ey + 9 * s], fill=black)
        d.ellipse([ex - 2 * s, ey - 3 * s, ex + 1.5 * s, ey + 1 * s], fill=white)
        if is_minnie:
            # Cute curved eyelashes
            lx = ex + side * 7 * s
            d.line([(lx, ey - 10 * s), (lx + side * 6 * s, ey - 16 * s)], fill=black, width=int(2.0 * s))
            d.line([(lx, ey - 4 * s), (lx + side * 7 * s, ey - 8 * s)], fill=black, width=int(1.8 * s))

    # Button nose + cheerful smile
    d.ellipse([(233 - 10) * s, (233 - 38) * s, (233 + 10) * s, (233 - 24) * s], fill=black)
    d.arc([(233 - 24) * s, (233 - 34) * s, (233 + 24) * s, (233 - 10) * s], start=15, end=165, fill=black, width=int(2.6 * s))

    if is_minnie:
        # Vibrant crimson-red polka-dot bow between the ears
        d.polygon([(cx, (233 - 92) * s), ((233 - 46) * s, (233 - 122) * s), ((233 - 40) * s, (233 - 76) * s)], fill=red, outline=black, width=int(2.0 * s))
        d.polygon([(cx, (233 - 92) * s), ((233 + 46) * s, (233 - 122) * s), ((233 + 40) * s, (233 - 76) * s)], fill=red, outline=black, width=int(2.0 * s))
        d.ellipse([(233 - 12) * s, (233 - 104) * s, (233 + 12) * s, (233 - 80) * s], fill=red, outline=black, width=int(2.0 * s))
        for dx, dy in [(-26, -104), (-18, -88), (26, -104), (18, -88), (0, -92)]:
            d.ellipse([(233 + dx - 4) * s, (233 + dy - 4) * s, (233 + dx + 4) * s, (233 + dy + 4) * s], fill=white)


# ── 3 & 4. Krono Classic Mouse (Mickey) & Krono Polka Mouse (Minnie) ──────────

def draw_cartoon_glove_arm(
    w: int,
    h: int,
    px: int,
    py: int,
    *,
    sleeve_w: float,
    glove_scale: float,
) -> Image.Image:
    """High-craft classic cartoon white-gloved pointing arm (12 o'clock upright)."""
    def _draw(dr: ImageDraw.ImageDraw, cx: int, cy: int):
        sw = sleeve_w * SS
        blk = (14, 14, 18, 255)
        wht = (255, 255, 255, 255)
        shd = (224, 228, 236, 255)
        outline = (20, 22, 28, 255)
        out_w = int(2.4 * SS)

        cuff_y = int(52 * glove_scale * SS)
        # Round black shoulder cap + tapered sleeve with crisp rim highlight on dark dial
        dr.rounded_rectangle([cx - sw, cuff_y - 2 * SS, cx + sw, cy + sw], radius=sw, fill=blk, outline=(245, 245, 250, 165), width=int(1.6 * SS))
        dr.ellipse([cx - sw * 1.12, cy - sw * 1.12, cx + sw * 1.12, cy + sw * 1.12], fill=blk)

        # Folded white glove cuff (firmly connected to sleeve & palm)
        cw = sw * 1.55
        palm_cy = cuff_y - 16 * glove_scale * SS
        dr.rounded_rectangle([cx - cw, cuff_y - 12 * glove_scale * SS, cx + cw, cuff_y + 8 * glove_scale * SS], radius=8 * SS, fill=shd, outline=outline, width=out_w)
        # Plump palm overlapping the cuff top with zero gap
        pr = cw * 1.24
        dr.ellipse([cx - pr, palm_cy - pr * 0.85, cx + pr, palm_cy + pr * 0.90], fill=wht, outline=outline, width=out_w)
        # Curled fingers on right side
        dr.ellipse([cx + pr * 0.35, palm_cy - pr * 0.65, cx + pr * 1.16, palm_cy + pr * 0.25], fill=shd, outline=outline, width=int(2.0 * SS))
        # Side thumb stub on left side
        dr.ellipse([cx - pr * 1.16, palm_cy - pr * 0.25, cx - pr * 0.35, palm_cy + pr * 0.55], fill=wht, outline=outline, width=int(2.0 * SS))
        # Long pointing index finger straight up
        fw = 6.4 * glove_scale * SS
        dr.rounded_rectangle([cx - fw, 6 * SS, cx + fw, palm_cy + 4 * SS], radius=fw, fill=wht, outline=outline, width=out_w)
        # Smooth white interior so finger, palm, and cuff join seamlessly
        dr.ellipse([cx - pr * 0.80, palm_cy - pr * 0.62, cx + pr * 0.80, palm_cy + pr * 0.65], fill=wht)
        dr.line([(cx - cw + 4 * SS, cuff_y - 8 * glove_scale * SS), (cx + cw - 4 * SS, cuff_y - 8 * glove_scale * SS)], fill=shd, width=int(3.0 * SS))
        # Iconic 3 black dorsal lines on back of glove
        for off in (-6.0, 0.0, 6.0):
            ox = cx + off * glove_scale * SS
            dr.line([(ox, palm_cy - 1 * SS), (ox, palm_cy + 10 * glove_scale * SS)], fill=outline, width=int(1.9 * SS))

    return make_hand(w, h, px, py, _draw)


def build_mouse_face(*, is_minnie: bool) -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    lum = 0.55 + 0.45 * np.exp(-r * r * 2.0)
    if is_minnie:
        rgb[:, :, 0] = 34 * lum
        rgb[:, :, 1] = 16 * lum
        rgb[:, :, 2] = 30 * lum
    else:
        rgb[:, :, 0] = 22 * lum
        rgb[:, :, 1] = 24 * lum
        rgb[:, :, 2] = 32 * lum
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    accent = (244, 114, 182, 255) if is_minnie else (250, 204, 21, 255)
    num_col = (255, 238, 244, 255) if is_minnie else (248, 250, 252, 255)
    d.ellipse([HC - 0.96 * HC, HC - 0.96 * HC, HC + 0.96 * HC, HC + 0.96 * HC], outline=accent, width=int(2.2 * SS))
    f_num = ImageFont.truetype(FONT_HEAVY, 32 * SS)
    for hr in range(1, 13):
        a = math.radians(hr * 30 - 90)
        d.text((HC + math.cos(a) * 190 * SS, HC + math.sin(a) * 190 * SS), str(hr), font=f_num, fill=num_col, anchor="mm")

    # Composite armless real character positioned so shoulder/chest lands at (HC, HC)
    asset_name = "minnie_armless.png" if is_minnie else "mickey_armless.png"
    char_img = Image.open(Path(__file__).resolve().parent / "assets" / asset_name).convert("RGBA")
    # Measure shoulder anchor in raw image coords before cropping
    raw_pivot = (640.0, 915.0) if is_minnie else (755.0, 745.0)
    bbox = char_img.getbbox()
    if bbox:
        char_img = char_img.crop(bbox)
        raw_pivot = (raw_pivot[0] - bbox[0], raw_pivot[1] - bbox[1])
    target_h = 278 * SS
    scale = target_h / char_img.height
    nw = max(1, int(round(char_img.width * scale)))
    nh = max(1, int(round(char_img.height * scale)))
    char_img = char_img.resize((nw, nh), Image.Resampling.LANCZOS)
    px = int(round(HC - raw_pivot[0] * scale))
    py = int(round(HC - raw_pivot[1] * scale))
    img.paste(char_img, (px, py), char_img)

    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    # Rotating classic cartoon white-gloved arms as hour & minute hands
    h_hand = draw_cartoon_glove_arm(58, 148, 29, 130, sleeve_w=6.8, glove_scale=1.0)
    m_hand = draw_cartoon_glove_arm(52, 192, 26, 174, sleeve_w=5.8, glove_scale=0.92)
    s_col = (244, 63, 94, 255) if is_minnie else (250, 204, 21, 255)
    s_hand = make_hand(18, 224, 9, 184, lambda dr, cx, cy: (
        dr.line([(cx, 10 * SS), (cx, cy + 24 * SS)], fill=s_col, width=int(2.4 * SS)),
        dr.ellipse([cx - 5 * SS, cy - 5 * SS, cx + 5 * SS, cy + 5 * SS], fill=s_col, outline=(14, 16, 22, 255), width=int(1.6 * SS)),
    ))
    fh = make_hand(28, 146, 14, 126, lambda dr, cx, cy: dr.line([(cx, 14 * SS), (cx, cy)], fill=accent, width=int(3.2 * SS)))
    fm = make_hand(22, 190, 11, 172, lambda dr, cx, cy: dr.line([(cx, 10 * SS), (cx, cy)], fill=num_col, width=int(2.6 * SS)))

    prev = bg.convert("RGBA")
    paste_rotated(prev, h_hand, 29, 130, 300)
    paste_rotated(prev, m_hand, 26, 174, 60)
    paste_rotated(prev, s_hand, 9, 184, 210)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        pointer_item("hour", "Hours_8888.png", 58, 148, 29, 130, 300),
        pointer_item("min", "Minutes_8888.png", 52, 192, 26, 174, 60),
        pointer_item("second", "Seconds_8888.png", 18, 224, 9, 184, 210),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 28, 146, 14, 126, 300), pointer_item("min", "Fade_Minutes_8888.png", 22, 190, 11, 172, 60)]
    if is_minnie:
        return package_face("Krono_Minnie_01", "Krono Polka Mouse", 2, bg, prev, items, fade, [], [], assets)
    return package_face("Krono_Mickey_01", "Krono Classic Mouse", 2, bg, prev, items, fade, [], [], assets)


# ── 5. Krono Numerals Duo (Giant Solid Hour + Hollow Outline Minute) ──────────

def build_num_duo() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 0.0, dtype=np.float32)
    rgb[r > 0.992] = 0
    bg = Image.fromarray(rgb.astype(np.uint8), "RGB").resize((SIZE, SIZE), Image.Resampling.LANCZOS)
    coral = (255, 94, 58, 255)

    # Preview composited from actual generated sprites so outline matches 100%
    prev = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 255))

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 104, 152, 148, coral, font_path=FONT_EXTRABOLD)
        render_digits(fw / "Mn", "Mn", 104, 152, 148, coral, font_path=FONT_EXTRABOLD, hollow=True, outline_px=14)
        # Build faithful preview showing 10 / 09
        for i, d_ch in enumerate(["1", "0"]):
            sp = Image.open(fw / "Hr" / f"Hr_{d_ch}_8888.png").convert("RGBA")
            prev.alpha_composite(sp, (129 + i * 104, 70))
        for i, d_ch in enumerate(["0", "9"]):
            sp = Image.open(fw / "Mn" / f"Mn_{d_ch}_8888.png").convert("RGBA")
            prev.alpha_composite(sp, (129 + i * 104, 240))

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "text", "type": "hour", "x": 129, "y": 70, "w": 208, "h": 152, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 129, "y": 240, "w": 208, "h": 152, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 129, "y": 70, "w": 208, "h": 152, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        {"widget": "text", "type": "min", "x": 129, "y": 240, "w": 208, "h": 152, "fontnum": 10, "font": "Mn", "min_numwidth": 2, "enable_font": 0, "align": "center"},
    ]
    # Run asset_fn before saving preview by calling package_face wrapper manually
    out_dir = CUSTOM_ROOT / "Krono_NumDuo_01"
    fw_dir = out_dir / "extracted" / "firmware"
    if out_dir.exists():
        shutil.rmtree(out_dir)
    fw_dir.mkdir(parents=True, exist_ok=True)
    bg.save(fw_dir / "BG_0565.bmp", format="BMP")
    assets(fw_dir)
    prev = circular_mask(prev)
    prev.save(out_dir / "preview.png")
    prev_rgb = Image.new("RGB", (SIZE, SIZE), (0, 0, 0))
    prev_rgb.paste(prev, (0, 0), prev)
    prev_rgb.resize((260, 260), Image.Resampling.LANCZOS).save(fw_dir / "preview_0565.bmp", format="BMP")
    dial_json = {
        "frame_version": 1, "dial_version": 1, "name": "Krono_NumDuo_01", "preview": "preview_0565.bmp",
        "dial_type": 1, "resolution_ratio": "466x466", "platform": "ats3085s", "size": 160,
        "describe_name": "Krono Numerals Duo", "enable_pic_compress": 0, "item": items, "fade_item": fade,
    }
    file_json = {"item": [{"name": "Hr", "format": "png"}, {"name": "Mn", "format": "png"}], "fade_item": [{"name": "Hr", "format": "png"}, {"name": "Mn", "format": "png"}]}
    (fw_dir / "dial.json").write_text(json.dumps(dial_json, indent=2), encoding="utf-8")
    (fw_dir / "file.json").write_text(json.dumps(file_json, indent=2), encoding="utf-8")
    zip_path = out_dir / "Krono_NumDuo_01.zip"
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for p in sorted(fw_dir.rglob("*")):
            if p.is_file():
                zf.write(p, arcname=str(p.relative_to(out_dir / "extracted")))
    sz = zip_path.stat().st_size
    kb = max(40, sz // 1024)
    print(f"  Built {'Krono Numerals Duo':22s} -> {zip_path.name} ({kb} KB)")
    return {"name": "Krono Numerals Duo", "fileName": "Krono_NumDuo_01", "type": 1, "kb": kb, "sz": sz, "_preview": prev}


# ── 6. Krono Numerals Mono (Massive Single Hour Numeral + Analog Hands) ───────

def build_num_mono() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    rgb = np.full((HI, HI, 3), 0.0, dtype=np.float32)
    rgb[r > 0.992] = 0
    img = Image.fromarray(rgb.astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    teal = (45, 212, 191, 255)
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        r1 = (204 if i % 5 == 0 else 212) * SS
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 222 * SS, HC + sa * 222 * SS)], fill=(45, 212, 191, 180 if i % 5 == 0 else 75), width=int((2.6 if i % 5 == 0 else 1.3) * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(26, 134, 13, 114, lambda dr, px, py: dr.rounded_rectangle([px - 6.5 * SS, 10 * SS, px + 6.5 * SS, py + 12 * SS], radius=6.5 * SS, fill=(248, 250, 252, 235)))
    m_hand = make_hand(20, 194, 10, 174, lambda dr, px, py: dr.rounded_rectangle([px - 4.5 * SS, 8 * SS, px + 4.5 * SS, py + 14 * SS], radius=4.5 * SS, fill=(255, 255, 255, 255)))
    s_hand = make_hand(16, 224, 8, 184, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=(251, 113, 133, 255), width=int(2.4 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=(251, 113, 133, 255)),
    ))
    fm = make_hand(20, 194, 10, 174, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=(248, 250, 252, 210), width=int(2.6 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.text((233, 233), "10", font=ImageFont.truetype(FONT_HEAVY, 200), fill=(45, 212, 191, 215), anchor="mm")
    paste_rotated(prev, h_hand, 13, 114, 305)
    paste_rotated(prev, m_hand, 10, 174, 60)
    paste_rotated(prev, s_hand, 8, 184, 212)

    def assets(fw: Path):
        render_digits(fw / "Hr", "Hr", 142, 204, 200, (45, 212, 191, 215), font_path=FONT_HEAVY)
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "text", "type": "hour", "x": 91, "y": 131, "w": 284, "h": 204, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 26, 134, 13, 114, 305),
        pointer_item("min", "Minutes_8888.png", 20, 194, 10, 174, 60),
        pointer_item("second", "Seconds_8888.png", 16, 224, 8, 184, 212),
    ]
    fade = [
        {"widget": "text", "type": "hour", "x": 91, "y": 131, "w": 284, "h": 204, "fontnum": 10, "font": "Hr", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("min", "Fade_Minutes_8888.png", 20, 194, 10, 174, 60),
    ]
    return package_face("Krono_NumMono_01", "Krono Numerals Mono", 2, bg, prev, items, fade, ["Hr"], ["Hr"], assets)


# ── 7. Krono Typograph (Classic Editorial Serif Dial) ─────────────────────────

def build_typograph() -> dict[str, Any]:
    _, _, r, _ = radial_coords()
    lum = 0.45 + 0.55 * np.exp(-r * r * 2.0)
    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 14 * lum
    rgb[:, :, 1] = 22 * lum
    rgb[:, :, 2] = 44 * lum
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    ivory = (245, 239, 226, 255)
    red = (239, 68, 68, 255)
    d.ellipse([HC - 0.93 * HC, HC - 0.93 * HC, HC + 0.93 * HC, HC + 0.93 * HC], outline=(245, 239, 226, 120), width=int(1.6 * SS))
    for i in range(60):
        a = math.radians(i * 6 - 90)
        ca, sa = math.cos(a), math.sin(a)
        r1 = (206 if i % 5 == 0 else 210) * SS
        d.line([(HC + ca * r1, HC + sa * r1), (HC + ca * 216 * SS, HC + sa * 216 * SS)], fill=ivory if i % 5 == 0 else (245, 239, 226, 100), width=int((2.2 if i % 5 == 0 else 1.2) * SS))
    f_num = ImageFont.truetype(FONT_SERIF_BOLD, 38 * SS)
    for hr in range(1, 13):
        a = math.radians(hr * 30 - 90)
        d.text((HC + math.cos(a) * 168 * SS, HC + math.sin(a) * 168 * SS), str(hr), font=f_num, fill=ivory, anchor="mm")
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(26, 146, 13, 126, lambda dr, px, py: dr.polygon([(px, 12 * SS), (px - 7 * SS, py - 8 * SS), (px, py + 12 * SS), (px + 7 * SS, py - 8 * SS)], fill=ivory))
    m_hand = make_hand(20, 198, 10, 178, lambda dr, px, py: dr.polygon([(px, 8 * SS), (px - 5 * SS, py - 10 * SS), (px, py + 14 * SS), (px + 5 * SS, py - 10 * SS)], fill=ivory))
    s_hand = make_hand(18, 226, 9, 186, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 28 * SS)], fill=red, width=int(2.0 * SS)),
        dr.ellipse([px - 5 * SS, 34 * SS, px + 5 * SS, 44 * SS], fill=red),
        dr.ellipse([px - 4 * SS, py - 4 * SS, px + 4 * SS, py + 4 * SS], fill=ivory),
    ))
    fh = make_hand(26, 146, 13, 126, lambda dr, px, py: dr.line([(px, 14 * SS), (px, py)], fill=ivory, width=int(3.0 * SS)))
    fm = make_hand(20, 198, 10, 178, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=ivory, width=int(2.4 * SS)))

    prev = bg.convert("RGBA")
    pd = ImageDraw.Draw(prev, "RGBA")
    pd.text((233, 318), "MON 21", font=ImageFont.truetype(FONT_BOLD, 19), fill=(226, 214, 190, 235), anchor="mm")
    paste_rotated(prev, h_hand, 13, 126, 305)
    paste_rotated(prev, m_hand, 10, 178, 60)
    paste_rotated(prev, s_hand, 9, 186, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")
        render_digits(fw / "Num", "Num", 18, 26, 21, ivory)
        render_weekdays(fw / "Week", 72, 26, 19, (226, 214, 190, 240), red)

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        {"widget": "array", "type": "week", "x": 175, "y": 305, "w": 72, "h": 26, "count": 7, "array_img": "Week"},
        {"widget": "text", "type": "day", "x": 251, "y": 305, "w": 38, "h": 26, "fontnum": 10, "font": "Num", "min_numwidth": 2, "enable_font": 0, "align": "center"},
        pointer_item("hour", "Hours_8888.png", 26, 146, 13, 126, 305),
        pointer_item("min", "Minutes_8888.png", 20, 198, 10, 178, 60),
        pointer_item("second", "Seconds_8888.png", 18, 226, 9, 186, 212),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 26, 146, 13, 126, 305), pointer_item("min", "Fade_Minutes_8888.png", 20, 198, 10, 178, 60)]
    return package_face("Krono_Typograph_01", "Krono Typograph", 2, bg, prev, items, fade, ["Num", "Week"], [], assets)


# ── 8. Krono Unity Lights (Pan-African Volumetric Radial Light Rays) ──────────

def build_unity_lights() -> dict[str, Any]:
    _, _, r, theta = radial_coords()
    # Two dramatic sweeping light cones: crimson red (upper) & emerald green (lower)
    red_cone = np.exp(-((np.sin(theta + math.pi * 0.5)) ** 2) * 5.0) * np.clip(np.cos(theta + math.pi * 0.5), 0, 1)
    green_cone = np.exp(-((np.sin(theta - math.pi * 0.5)) ** 2) * 5.0) * np.clip(np.cos(theta - math.pi * 0.5), 0, 1)
    ray_mod = 0.72 + 0.28 * np.cos(theta * 24.0)
    fade_r = np.exp(-r * r * 0.9) * np.clip(1.0 - r * 0.15, 0, 1)

    rgb = np.zeros((HI, HI, 3), dtype=np.float32)
    rgb[:, :, 0] = 245 * red_cone * ray_mod * fade_r + 35 * np.exp(-r * r * 5.5)
    rgb[:, :, 1] = 200 * green_cone * ray_mod * fade_r + 22 * red_cone * fade_r + 25 * np.exp(-r * r * 5.5)
    rgb[:, :, 2] = 68 * green_cone * ray_mod * fade_r + 28 * red_cone * fade_r
    rgb[r > 0.992] = 0
    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img, "RGBA")
    white = (248, 250, 252, 255)
    f_card = ImageFont.truetype(FONT_HEAVY, 36 * SS)
    for txt, deg in [("12", 0), ("3", 90), ("6", 180), ("9", 270)]:
        a = math.radians(deg - 90)
        d.text((HC + math.cos(a) * 184 * SS, HC + math.sin(a) * 184 * SS), txt, font=f_card, fill=white, anchor="mm")
    for hr in range(12):
        if hr % 3 == 0:
            continue
        a = math.radians(hr * 30 - 90)
        ca, sa = math.cos(a), math.sin(a)
        d.line([(HC + ca * 176 * SS, HC + sa * 176 * SS), (HC + ca * 204 * SS, HC + sa * 204 * SS)], fill=(255, 255, 255, 210), width=int(3.6 * SS))
    bg = img.resize((SIZE, SIZE), Image.Resampling.LANCZOS)

    h_hand = make_hand(28, 146, 14, 126, lambda dr, px, py: (
        dr.polygon([(px, 12 * SS), (px - 8 * SS, 36 * SS), (px - 7 * SS, py + 12 * SS), (px + 7 * SS, py + 12 * SS), (px + 8 * SS, 36 * SS)], fill=white),
        dr.rectangle([px - 3 * SS, 28 * SS, px + 3 * SS, py - 24 * SS], fill=(239, 68, 68, 255)),
    ))
    m_hand = make_hand(22, 196, 11, 176, lambda dr, px, py: (
        dr.polygon([(px, 8 * SS), (px - 6 * SS, 30 * SS), (px - 5 * SS, py + 14 * SS), (px + 5 * SS, py + 14 * SS), (px + 6 * SS, 30 * SS)], fill=white),
        dr.rectangle([px - 2.5 * SS, 26 * SS, px + 2.5 * SS, py - 22 * SS], fill=(34, 197, 94, 255)),
    ))
    s_hand = make_hand(16, 224, 8, 184, lambda dr, px, py: (
        dr.line([(px, 10 * SS), (px, py + 26 * SS)], fill=(250, 204, 21, 255), width=int(2.2 * SS)),
        dr.ellipse([px - 5 * SS, py - 5 * SS, px + 5 * SS, py + 5 * SS], fill=(250, 204, 21, 255)),
    ))
    fh = make_hand(28, 146, 14, 126, lambda dr, px, py: dr.line([(px, 14 * SS), (px, py)], fill=(239, 68, 68, 230), width=int(3.2 * SS)))
    fm = make_hand(22, 196, 11, 176, lambda dr, px, py: dr.line([(px, 10 * SS), (px, py)], fill=(34, 197, 94, 230), width=int(2.6 * SS)))

    prev = bg.convert("RGBA")
    paste_rotated(prev, h_hand, 14, 126, 305)
    paste_rotated(prev, m_hand, 11, 176, 60)
    paste_rotated(prev, s_hand, 8, 184, 212)

    def assets(fw: Path):
        h_hand.save(fw / "Hours_8888.png")
        m_hand.save(fw / "Minutes_8888.png")
        s_hand.save(fw / "Seconds_8888.png")
        fh.save(fw / "Fade_Hours_8888.png")
        fm.save(fw / "Fade_Minutes_8888.png")

    items = [
        {"widget": "icon", "type": "background", "x": 0, "y": 0, "w": 466, "h": 466, "picture": "BG_0565.bmp"},
        pointer_item("hour", "Hours_8888.png", 28, 146, 14, 126, 305),
        pointer_item("min", "Minutes_8888.png", 22, 196, 11, 176, 60),
        pointer_item("second", "Seconds_8888.png", 16, 224, 8, 184, 212),
    ]
    fade = [pointer_item("hour", "Fade_Hours_8888.png", 28, 146, 14, 126, 305), pointer_item("min", "Fade_Minutes_8888.png", 22, 196, 11, 176, 60)]
    return package_face("Krono_UnityLights_01", "Krono Unity Lights", 2, bg, prev, items, fade, [], [], assets)


def main() -> None:
    print("Building 8 Apple watchOS classic inspired faces...")
    results = [
        build_flow(),
        build_flux(),
        build_mouse_face(is_minnie=False),
        build_mouse_face(is_minnie=True),
        build_num_duo(),
        build_num_mono(),
        build_typograph(),
        build_unity_lights(),
    ]

    cell = 260
    pad = 16
    sheet = Image.new("RGB", (cell * 4 + pad * 5, (cell + 32) * 2 + pad * 3), (10, 11, 14))
    draw = ImageDraw.Draw(sheet)
    lbl_font = ImageFont.truetype(FONT_BOLD, 14)
    for idx, res in enumerate(results):
        r_i, c_i = divmod(idx, 4)
        x = pad + c_i * (cell + pad)
        y = pad + r_i * (cell + 32 + pad)
        thumb = res["_preview"].resize((cell, cell), Image.Resampling.LANCZOS)
        sheet.paste(thumb, (x, y), thumb)
        draw.text((x + cell // 2, y + cell + 16), res["name"], font=lbl_font, fill=(226, 232, 240), anchor="mm")
    out_sheet = Path("/tmp/krono_apple_classics_8.png")
    sheet.save(out_sheet)
    print(f"Saved 2x4 contact sheet -> {out_sheet}")


if __name__ == "__main__":
    main()
