#!/usr/bin/env python3
"""Procedural generator for 5 bespoke quadrant-warped typographic watch faces.

Inspired by the stock "Full" (Twisted061109_02) and "Slim" (Twisted061109_03) faces.
Uses dial_type=6 with four giant 230x230 quadrant digits (hourhi/hourlo/minhi/minlo)
sculpted with Fong's elliptical-grid mapping to hug the 466x466 round AMOLED bezel.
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
Q_SIZE = 230
SS = 2
Q_HI = Q_SIZE * SS  # 460x460 supersampled quadrant
SRC_SIZE = 512      # tightly cropped square glyph source before warping
SQRT2 = math.sqrt(2.0)

QUADRANTS: list[tuple[str, int, int, int]] = [
    ("hourhi", 0, 0, 3),      # digits 0..2
    ("hourlo", 236, 0, 10),   # digits 0..9
    ("minhi", 0, 236, 6),     # digits 0..5
    ("minlo", 236, 236, 10),  # digits 0..9
]


def hex_to_rgb(h: str) -> tuple[int, int, int]:
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def render_tight_glyph(
    digit: str,
    font_path: str,
    *,
    inflate: int = 0,
    pad_frac: float = 0.03,
) -> np.ndarray:
    """Render a single digit tightly cropped & stretched into [0, 1] alpha SRC_SIZE square."""
    canvas = Image.new("L", (760, 760), 0)
    draw = ImageDraw.Draw(canvas)
    font = ImageFont.truetype(font_path, 520)
    draw.text((380, 380), digit, font=font, fill=255, anchor="mm")

    if inflate > 0:
        # Plump, rounded inflated strokes similar to stock "Full"
        canvas = canvas.filter(ImageFilter.MaxFilter(inflate * 2 + 1))
        canvas = canvas.filter(ImageFilter.GaussianBlur(radius=inflate * 0.9))
        arr = np.asarray(canvas, dtype=np.float32)
        arr = np.clip((arr - 110.0) * 6.0, 0, 255).astype(np.uint8)
        canvas = Image.fromarray(arr, mode="L")

    bbox = canvas.getbbox()
    if bbox is None:
        return np.zeros((SRC_SIZE, SRC_SIZE), dtype=np.float32)

    cropped = canvas.crop(bbox)
    pad = int(round(SRC_SIZE * pad_frac))
    inner = SRC_SIZE - 2 * pad
    stretched = cropped.resize((inner, inner), Image.Resampling.LANCZOS)

    out = Image.new("L", (SRC_SIZE, SRC_SIZE), 0)
    out.paste(stretched, (pad, pad))
    return np.asarray(out, dtype=np.float32) / 255.0


def bilinear_sample(src: np.ndarray, u: np.ndarray, v: np.ndarray) -> np.ndarray:
    """Vectorized bilinear interpolation on normalized [0, 1] coords."""
    h, w = src.shape
    fx = u * (w - 1)
    fy = v * (h - 1)
    x0 = np.floor(fx).astype(np.int32)
    y0 = np.floor(fy).astype(np.int32)
    x1 = np.clip(x0 + 1, 0, w - 1)
    y1 = np.clip(y0 + 1, 0, h - 1)
    x0 = np.clip(x0, 0, w - 1)
    y0 = np.clip(y0, 0, h - 1)

    dx = fx - np.floor(fx)
    dy = fy - np.floor(fy)

    valid = (u >= 0.0) & (u <= 1.0) & (v >= 0.0) & (v <= 1.0)
    c00 = src[y0, x0]
    c10 = src[y0, x1]
    c01 = src[y1, x0]
    c11 = src[y1, x1]
    val = (
        c00 * (1.0 - dx) * (1.0 - dy)
        + c10 * dx * (1.0 - dy)
        + c01 * (1.0 - dx) * dy
        + c11 * dx * dy
    )
    return np.where(valid, val, 0.0)


def warp_to_quadrant(
    src_alpha: np.ndarray,
    quad_name: str,
    qx: int,
    qy: int,
    color_hex: str,
    *,
    blend: float = 0.96,
    r_outer: float = 224.0,
    hollow: bool = False,
    outline_px: int = 5,
    glow_radius: float = 6.0,
) -> Image.Image:
    """Map square glyph alpha into a 230x230 quadrant hugging the 466x466 circle."""
    # Map each supersampled pixel into global screen coords relative to (CENTER, CENTER)
    py_idx, px_idx = np.mgrid[0:Q_HI, 0:Q_HI].astype(np.float32)
    gx = qx + (px_idx + 0.5) / SS
    gy = qy + (py_idx + 0.5) / SS

    # Quadrant gap margin keeps the cross-shaped separation crisp like Full/Slim
    dx_abs = np.abs(gx - CENTER)
    dy_abs = np.abs(gy - CENTER)
    gap = 3.0  # matches 230 + 6 + 230 = 466

    # Outward normalized coords in [0, 1] measured from inner corner to r_outer
    span = r_outer - gap
    xn = np.clip((dx_abs - gap) / span, 0.0, 1.5)
    yn = np.clip((dy_abs - gap) / span, 0.0, 1.5)

    rad = np.sqrt(xn * xn + yn * yn)
    # Also compute true radial distance from watch center for razor-sharp bezel arc
    true_r = np.sqrt((gx - CENTER) ** 2 + (gy - CENTER) ** 2)
    feather = np.clip((r_outer - true_r) / 1.5, 0.0, 1.0)

    # Clamp into unit disk before Fong's inverse elliptical-grid mapping (disk -> square)
    scale = np.maximum(1.0, rad)
    xc = xn / scale
    yc = yn / scale

    t1 = 2.0 + xc * xc - yc * yc
    t2 = 2.0 - xc * xc + yc * yc
    s_ell = 0.5 * (
        np.sqrt(np.maximum(0.0, t1 + 2.0 * SQRT2 * xc))
        - np.sqrt(np.maximum(0.0, t1 - 2.0 * SQRT2 * xc))
    )
    t_ell = 0.5 * (
        np.sqrt(np.maximum(0.0, t2 + 2.0 * SQRT2 * yc))
        - np.sqrt(np.maximum(0.0, t2 - 2.0 * SQRT2 * yc))
    )

    s = np.clip(blend * s_ell + (1.0 - blend) * xc, 0.0, 1.0)
    t = np.clip(blend * t_ell + (1.0 - blend) * yc, 0.0, 1.0)

    # Orient (s, t) according to quadrant so digit reads upright
    if quad_name == "hourhi":
        u, v = 1.0 - s, 1.0 - t
    elif quad_name == "hourlo":
        u, v = s, 1.0 - t
    elif quad_name == "minhi":
        u, v = 1.0 - s, t
    else:  # minlo
        u, v = s, t

    sampled = bilinear_sample(src_alpha, u, v) * feather

    r, g, b = hex_to_rgb(color_hex)

    if hollow:
        # Convert filled warped alpha into a crisp, high-contrast hollow outline
        # (no fuzzy blur halo so LZ4 compresses the transparent background cleanly)
        alpha_img = Image.fromarray(np.clip(sampled * 255.0, 0, 255).astype(np.uint8), mode="L")
        k = outline_px * 2 + 1
        outer = alpha_img.filter(ImageFilter.MaxFilter(k))
        inner = alpha_img.filter(ImageFilter.MinFilter(max(3, outline_px | 1)))
        ring_arr = np.clip(
            np.asarray(outer, dtype=np.float32) - np.asarray(inner, dtype=np.float32),
            0.0,
            255.0,
        ) * feather
        out_a = np.where(ring_arr < 8.0, 0, ring_arr).astype(np.uint8)
        rgba = np.zeros((Q_HI, Q_HI, 4), dtype=np.uint8)
        rgba[:, :, 0] = r
        rgba[:, :, 1] = g
        rgba[:, :, 2] = b
        rgba[:, :, 3] = out_a
    else:
        alpha_u8 = np.clip(sampled * 255.0, 0, 255).astype(np.uint8)
        rgba = np.zeros((Q_HI, Q_HI, 4), dtype=np.uint8)
        rgba[:, :, 0] = r
        rgba[:, :, 1] = g
        rgba[:, :, 2] = b
        rgba[:, :, 3] = alpha_u8

    return Image.fromarray(rgba, mode="RGBA").resize((Q_SIZE, Q_SIZE), Image.Resampling.LANCZOS)


def circular_mask(img: Image.Image) -> Image.Image:
    mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(mask).ellipse([1, 1, SIZE - 2, SIZE - 2], fill=255)
    out = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    out.paste(img.convert("RGBA"), (0, 0), mask)
    return out


def build_face(spec: dict[str, Any]) -> dict[str, Any]:
    dial_name = spec["fileName"]
    display_name = spec["name"]
    out_dir = CUSTOM_ROOT / dial_name
    fw_dir = out_dir / "extracted" / "firmware"
    if out_dir.exists():
        shutil.rmtree(out_dir)
    fw_dir.mkdir(parents=True, exist_ok=True)

    # Pure AMOLED black background
    bg = Image.new("RGB", (SIZE, SIZE), (0, 0, 0))
    bg.save(fw_dir / "BG_0565.bmp", format="BMP")

    # Pre-render tightly cropped digits 0..9 once per face
    glyph_cache: dict[str, np.ndarray] = {}
    for d in range(10):
        glyph_cache[str(d)] = render_tight_glyph(
            str(d),
            spec["font"],
            inflate=spec.get("inflate", 0),
            pad_frac=spec.get("pad_frac", 0.02),
        )

    preview_digits = {"hourhi": "1", "hourlo": "0", "minhi": "0", "minlo": "8"}
    preview_sprites: dict[str, Image.Image] = {}

    items: list[dict[str, Any]] = []
    fade_items: list[dict[str, Any]] = []
    file_folders: list[dict[str, str]] = []

    if spec.get("battery_arc"):
        items.append({
            "widget": "arc",
            "type": "battery",
            "x": 4,
            "y": 4,
            "w": 458,
            "h": 458,
            "start_angle": 0,
            "end_angle": 360,
            "fgcolor": spec["arc_fg"],
            "bgcolor": spec["arc_bg"],
            "radius": 4,
            "arc_width": 4,
            "mode": 0,
        })

    for q_idx, (q_name, qx, qy, count) in enumerate(QUADRANTS):
        q_dir = fw_dir / q_name
        q_dir.mkdir(parents=True, exist_ok=True)
        color = spec["colors"][q_name]
        for d in range(count):
            sprite = warp_to_quadrant(
                glyph_cache[str(d)],
                q_name,
                qx,
                qy,
                color,
                blend=spec.get("blend", 0.96),
                r_outer=spec.get("r_outer", 224.0),
                hollow=spec.get("hollow", False),
                outline_px=spec.get("outline_px", 5),
                glow_radius=spec.get("glow_radius", 5.0),
            )
            sprite.save(q_dir / f"{q_name}_{d}_8888.png")
            if str(d) == preview_digits[q_name]:
                preview_sprites[q_name] = sprite

        items.append({
            "widget": "text",
            "type": q_name,
            "serial_number": 7 + q_idx,
            "x": qx,
            "y": qy,
            "w": Q_SIZE,
            "h": Q_SIZE,
            "fontnum": count,
            "font": q_name,
            "enable_font": 0,
            "color": color,
            "align": "center",
        })
        fade_items.append({
            "widget": "text",
            "type": q_name,
            "serial_number": 7 + q_idx,
            "x": qx,
            "y": qy,
            "w": Q_SIZE,
            "h": Q_SIZE,
            "fontnum": count,
            "font": q_name,
            "enable_font": 0,
            "display_opa": 30,
            "color": color,
            "align": "center",
        })
        file_folders.append({"name": q_name, "format": "png"})

    # Composite faithful preview directly from the generated 1-0 / 0-8 sprites
    prev = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 255))
    if spec.get("battery_arc"):
        pd = ImageDraw.Draw(prev, "RGBA")
        pd.arc([4, 4, 462, 462], start=0, end=360, fill=hex_to_rgb(spec["arc_bg"]) + (255,), width=4)
        pd.arc([4, 4, 462, 462], start=-90, end=220, fill=hex_to_rgb(spec["arc_fg"]) + (255,), width=4)
    for q_name, qx, qy, _ in QUADRANTS:
        prev.alpha_composite(preview_sprites[q_name], (qx, qy))
    prev = circular_mask(prev)
    prev.save(out_dir / "preview.png")

    prev_rgb = Image.new("RGB", (SIZE, SIZE), (0, 0, 0))
    prev_rgb.paste(prev, (0, 0), prev)
    prev_rgb.resize((260, 260), Image.Resampling.LANCZOS).save(fw_dir / "preview_0565.bmp", format="BMP")

    dial_json = {
        "frame_version": 1,
        "dial_version": 1,
        "name": dial_name,
        "preview": "preview_0565.bmp",
        "dial_type": 6,
        "resolution_ratio": "466x466",
        "platform": "ats3085s",
        "size": 180,
        "describe_name": display_name,
        "enable_pic_compress": 0,
        "item": items,
        "fade_item": fade_items,
    }
    file_json = {
        "item": file_folders,
        "fade_item": [],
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
    print(f"  Built {display_name:22s} -> {zip_path.name} ({kb} KB, {sz} bytes)")
    return {
        "id": f"custom-{dial_name.lower().replace('_', '-')}",
        "name": display_name,
        "fileName": dial_name,
        "type": 6,
        "packageSize": kb,
        "dialVersion": "1",
        "category": "custom",
        "folder": f"custom/{dial_name}",
        "zipFile": zip_path.name,
        "author": "Krono",
        "hasZip": True,
        "hasPreview": True,
        "zipBytes": sz,
        "error": None,
        "_preview": prev,
    }


def main() -> None:
    specs: list[dict[str, Any]] = [
        {
            "fileName": "Krono_PopFull_01",
            "name": "Krono Pop Full",
            "font": "/usr/share/fonts/TTF/FiraSans-Ultra.ttf",
            "inflate": 10,
            "blend": 1.0,
            "pad_frac": 0.02,
            "r_outer": 225.0,
            "colors": {
                "hourhi": "#C8FF2E",
                "hourlo": "#C8FF2E",
                "minhi": "#C8FF2E",
                "minlo": "#C8FF2E",
            },
        },
        {
            "fileName": "Krono_VogueSlim_01",
            "name": "Krono Vogue Slim",
            "font": "/usr/share/fonts/gsfonts/P052-BoldItalic.otf",
            "inflate": 0,
            "blend": 0.92,
            "pad_frac": 0.02,
            "r_outer": 225.0,
            "colors": {
                "hourhi": "#F5D08A",
                "hourlo": "#F5D08A",
                "minhi": "#F5D08A",
                "minlo": "#F5D08A",
            },
        },
        {
            "fileName": "Krono_ChromeDuo_01",
            "name": "Krono Chrome Duo",
            "font": "/usr/share/fonts/TTF/FiraSans-UltraItalic.ttf",
            "inflate": 0,
            "blend": 0.96,
            "pad_frac": 0.02,
            "r_outer": 225.0,
            "colors": {
                "hourhi": "#38BDF8",
                "hourlo": "#38BDF8",
                "minhi": "#FB7185",
                "minlo": "#FB7185",
            },
        },
        {
            "fileName": "Krono_WireSlim_01",
            "name": "Krono Wire Slim",
            "font": "/usr/share/fonts/gsfonts/URWBookman-DemiItalic.otf",
            "inflate": 0,
            "blend": 0.95,
            "pad_frac": 0.04,
            "r_outer": 224.0,
            "hollow": True,
            "outline_px": 6,
            "glow_radius": 0.0,
            "colors": {
                "hourhi": "#C084FC",
                "hourlo": "#C084FC",
                "minhi": "#C084FC",
                "minlo": "#C084FC",
            },
        },
        {
            "fileName": "Krono_BrutalBlock_01",
            "name": "Krono Brutal Block",
            "font": "/usr/share/fonts/TTF/impact.ttf",
            "inflate": 0,
            "blend": 0.98,
            "pad_frac": 0.02,
            "r_outer": 216.0,
            "battery_arc": True,
            "arc_fg": "#FF453A",
            "arc_bg": "#222226",
            "colors": {
                "hourhi": "#F8FAFC",
                "hourlo": "#F8FAFC",
                "minhi": "#FF453A",
                "minlo": "#FF453A",
            },
        },
    ]

    print("Building 5 quadrant-warped typographic Krono watch faces...")
    results = [build_face(s) for s in specs]

    # 5-up horizontal contact sheet
    cell = 260
    pad = 16
    sheet = Image.new("RGB", (cell * 5 + pad * 6, cell + 34 + pad * 2), (10, 11, 14))
    draw = ImageDraw.Draw(sheet)
    lbl_font = ImageFont.truetype("/usr/share/fonts/TTF/DejaVuSans-Bold.ttf", 14)
    for idx, res in enumerate(results):
        x = pad + idx * (cell + pad)
        y = pad
        thumb = res["_preview"].resize((cell, cell), Image.Resampling.LANCZOS)
        sheet.paste(thumb, (x, y), thumb)
        draw.text((x + cell // 2, y + cell + 18), res["name"], font=lbl_font, fill=(226, 232, 240), anchor="mm")
    out_sheet = Path("/tmp/krono_5_quad_preview.png")
    sheet.save(out_sheet)
    print(f"Saved 5-up contact sheet -> {out_sheet}")


if __name__ == "__main__":
    main()
