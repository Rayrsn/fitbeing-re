#!/usr/bin/env python3
"""Generate 100% original clean-room packed A4 (4-bit alpha) vector icons for krono-os.

All icons are drawn procedurally via 4x supersampled geometric primitives in Pillow
(zero external or firmware assets).

Usage:
    python3 scripts/gen_icons.py --out os/src/gfx/icons.rs
"""
from __future__ import annotations

import argparse
import math
from pathlib import Path
from PIL import Image, ImageDraw


def pack_a4(img_l: Image.Image) -> bytes:
    w, h = img_l.size
    raw = img_l.tobytes()
    out = bytearray()
    for y in range(h):
        row = y * w
        for x in range(0, w, 2):
            p0 = min(15, (raw[row + x] + 8) // 17)
            p1 = min(15, (raw[row + x + 1] + 8) // 17) if x + 1 < w else 0
            out.append((p0 << 4) | p1)
    return bytes(out)


def render_icon(size: int, draw_fn) -> tuple[int, int, bytes]:
    ss = 4
    s = size * ss
    img = Image.new("L", (s, s), 0)
    d = ImageDraw.Draw(img)
    draw_fn(d, s)
    small = img.resize((size, size), Image.Resampling.BOX)
    return size, size, pack_a4(small)


def icon_heart(d: ImageDraw.ImageDraw, s: int):
    # Classic plump symmetric heart using parametric curve
    pts = []
    for i in range(96):
        t = (i / 96.0) * math.tau
        x = 16.0 * (math.sin(t) ** 3)
        y = -(13.0 * math.cos(t) - 5.0 * math.cos(2 * t) - 2.0 * math.cos(3 * t) - math.cos(4 * t))
        pts.append((s * 0.5 + x * s * 0.026, s * 0.47 + y * s * 0.026))
    d.polygon(pts, fill=255)


def icon_drop(d: ImageDraw.ImageDraw, s: int):
    pts = []
    cx = s * 0.5
    top_y = s * 0.12
    bot_cy = s * 0.62
    r = s * 0.27
    pts.append((cx, top_y))
    for i in range(41):
        a = -0.35 + (math.pi + 0.7) * (i / 40.0)
        pts.append((cx + math.cos(a) * r, bot_cy + math.sin(a) * r))
    d.polygon(pts, fill=255)


def icon_gps(d: ImageDraw.ImageDraw, s: int):
    pts = [
        (s * 0.84, s * 0.16),
        (s * 0.46, s * 0.86),
        (s * 0.41, s * 0.54),
        (s * 0.12, s * 0.48),
    ]
    d.polygon(pts, fill=255)


def icon_bt(d: ImageDraw.ImageDraw, s: int):
    w = max(2, round(s * 0.075))
    cx = s * 0.50
    pts = [
        (s * 0.28, s * 0.30),
        (s * 0.72, s * 0.66),
        (cx, s * 0.86),
        (cx, s * 0.14),
        (s * 0.72, s * 0.34),
        (s * 0.28, s * 0.70),
    ]
    d.line(pts, fill=255, width=w, joint="curve")


def icon_bolt(d: ImageDraw.ImageDraw, s: int):
    pts = [
        (s * 0.58, s * 0.08),
        (s * 0.22, s * 0.55),
        (s * 0.50, s * 0.55),
        (s * 0.42, s * 0.92),
        (s * 0.78, s * 0.44),
        (s * 0.50, s * 0.44),
    ]
    d.polygon(pts, fill=255)


def icon_sun(d: ImageDraw.ImageDraw, s: int):
    cx = cy = s * 0.5
    r = s * 0.21
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=255)
    rw = max(2, round(s * 0.075))
    for k in range(8):
        a = k * (math.tau / 8.0)
        x0 = cx + math.cos(a) * s * 0.31
        y0 = cy + math.sin(a) * s * 0.31
        x1 = cx + math.cos(a) * s * 0.44
        y1 = cy + math.sin(a) * s * 0.44
        d.line([(x0, y0), (x1, y1)], fill=255, width=rw)
        # Round caps
        cr = rw * 0.5
        d.ellipse([x0 - cr, y0 - cr, x0 + cr, y0 + cr], fill=255)
        d.ellipse([x1 - cr, y1 - cr, x1 + cr, y1 + cr], fill=255)


def icon_sound(d: ImageDraw.ImageDraw, s: int):
    # Speaker cone
    pts = [
        (s * 0.14, s * 0.39),
        (s * 0.31, s * 0.39),
        (s * 0.50, s * 0.22),
        (s * 0.50, s * 0.78),
        (s * 0.31, s * 0.61),
        (s * 0.14, s * 0.61),
    ]
    d.polygon(pts, fill=255)
    w = max(2, round(s * 0.07))
    cx, cy = s * 0.50, s * 0.50
    for rad in (0.17, 0.33):
        rr = s * rad
        d.arc([cx - rr, cy - rr, cx + rr, cy + rr], start=-46, end=46, fill=255, width=w)


def icon_vibrate(d: ImageDraw.ImageDraw, s: int):
    w = max(2, round(s * 0.07))
    d.rounded_rectangle([s * 0.31, s * 0.22, s * 0.69, s * 0.78], radius=s * 0.09, fill=255)
    d.rounded_rectangle([s * 0.39, s * 0.30, s * 0.61, s * 0.70], radius=s * 0.05, fill=0)
    for x in (0.16, 0.84):
        d.line([(s * x, s * 0.33), (s * x, s * 0.67)], fill=255, width=w)
        cr = w * 0.5
        d.ellipse([s * x - cr, s * 0.33 - cr, s * x + cr, s * 0.33 + cr], fill=255)
        d.ellipse([s * x - cr, s * 0.67 - cr, s * x + cr, s * 0.67 + cr], fill=255)


def icon_gear(d: ImageDraw.ImageDraw, s: int):
    cx = cy = s * 0.5
    rw = max(2, round(s * 0.13))
    for k in range(8):
        a = k * (math.tau / 8.0)
        x0 = cx + math.cos(a) * s * 0.24
        y0 = cy + math.sin(a) * s * 0.24
        x1 = cx + math.cos(a) * s * 0.41
        y1 = cy + math.sin(a) * s * 0.41
        d.line([(x0, y0), (x1, y1)], fill=255, width=rw)
        cr = rw * 0.45
        d.ellipse([x1 - cr, y1 - cr, x1 + cr, y1 + cr], fill=255)
    ro = s * 0.34
    d.ellipse([cx - ro, cy - ro, cx + ro, cy + ro], fill=255)
    ri = s * 0.15
    d.ellipse([cx - ri, cy - ri, cx + ri, cy + ri], fill=0)


def icon_play(d: ImageDraw.ImageDraw, s: int):
    pts = [(s * 0.28, s * 0.18), (s * 0.82, s * 0.50), (s * 0.28, s * 0.82)]
    d.polygon(pts, fill=255)


def icon_pause(d: ImageDraw.ImageDraw, s: int):
    d.rounded_rectangle([s * 0.23, s * 0.19, s * 0.42, s * 0.81], radius=s * 0.06, fill=255)
    d.rounded_rectangle([s * 0.58, s * 0.19, s * 0.77, s * 0.81], radius=s * 0.06, fill=255)


def icon_reset(d: ImageDraw.ImageDraw, s: int):
    w = max(2, round(s * 0.09))
    pad = s * 0.18
    d.arc([pad, pad, s - pad, s - pad], start=-130, end=155, fill=255, width=w)
    # Arrowhead pointing counter-clockwise at top-left
    pts = [
        (s * 0.19, s * 0.20),
        (s * 0.17, s * 0.44),
        (s * 0.41, s * 0.36),
    ]
    d.polygon(pts, fill=255)


def icon_face(d: ImageDraw.ImageDraw, s: int):
    cx = cy = s * 0.5
    w = max(2, round(s * 0.075))
    ro = s * 0.38
    d.ellipse([cx - ro, cy - ro, cx + ro, cy + ro], outline=255, width=w)
    d.line([(cx, cy), (cx, s * 0.26)], fill=255, width=w)
    d.line([(cx, cy), (s * 0.67, cy + s * 0.07)], fill=255, width=w)
    cr = w * 0.7
    d.ellipse([cx - cr, cy - cr, cx + cr, cy + cr], fill=255)


def icon_chevron_left(d: ImageDraw.ImageDraw, s: int):
    w = max(2, round(s * 0.11))
    d.line([(s * 0.64, s * 0.20), (s * 0.34, s * 0.50), (s * 0.64, s * 0.80)], fill=255, width=w, joint="curve")


def icon_chevron_right(d: ImageDraw.ImageDraw, s: int):
    w = max(2, round(s * 0.11))
    d.line([(s * 0.36, s * 0.20), (s * 0.66, s * 0.50), (s * 0.36, s * 0.80)], fill=255, width=w, joint="curve")


ICONS = [
    ("ICON_HEART_36", 36, icon_heart),
    ("ICON_HEART_18", 18, icon_heart),
    ("ICON_DROP_18", 18, icon_drop),
    ("ICON_GPS_18", 18, icon_gps),
    ("ICON_BT_16", 16, icon_bt),
    ("ICON_BOLT_16", 16, icon_bolt),
    ("ICON_SUN_22", 22, icon_sun),
    ("ICON_SOUND_22", 22, icon_sound),
    ("ICON_VIBRATE_22", 22, icon_vibrate),
    ("ICON_GEAR_22", 22, icon_gear),
    ("ICON_PLAY_24", 24, icon_play),
    ("ICON_PAUSE_24", 24, icon_pause),
    ("ICON_RESET_22", 22, icon_reset),
    ("ICON_FACE_22", 22, icon_face),
    ("ICON_CHEVRON_LEFT_18", 18, icon_chevron_left),
    ("ICON_CHEVRON_RIGHT_18", 18, icon_chevron_right),
]


def fmt_bytes(data: bytes, indent: str = "    ") -> str:
    return "\n".join(
        f"{indent}" + ", ".join(f"0x{b:02x}" for b in data[i : i + 16]) + ","
        for i in range(0, len(data), 16)
    )


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()

    out = [
        "//! Clean-room packed A4 (4-bit alpha) vector icon sprites for `krono-os`.",
        "//! Generated procedurally by `scripts/gen_icons.py` — zero firmware assets.",
        "",
        "#![allow(dead_code)]",
        "",
        "use super::prim::blend_rgb565;",
        "use crate::hal::{FB_HEIGHT, FB_WIDTH};",
        "",
        "#[derive(Clone, Copy)]",
        "pub struct IconA4 {",
        "    pub w: u8,",
        "    pub h: u8,",
        "    pub data: &'static [u8],",
        "}",
        "",
        "/// Draws `icon` centered at `(cx, cy)` tinted with `color`.",
        "pub unsafe fn draw_icon_centered(fb: *mut u16, icon: &IconA4, cx: i32, cy: i32, color: u16) {",
        "    let iw = icon.w as usize;",
        "    let ih = icon.h as usize;",
        "    let x0 = cx - (iw as i32) / 2;",
        "    let y0 = cy - (ih as i32) / 2;",
        "    let stride = (iw + 1) / 2;",
        "    let w_lim = FB_WIDTH as i32;",
        "    let h_lim = FB_HEIGHT as i32;",
        "    for ry in 0..ih {",
        "        let py = y0 + ry as i32;",
        "        if py < 0 || py >= h_lim {",
        "            continue;",
        "        }",
        "        let fb_row = fb.add((py as usize) * FB_WIDTH);",
        "        let src_row = ry * stride;",
        "        for rx in 0..iw {",
        "            let px = x0 + rx as i32;",
        "            if px < 0 || px >= w_lim {",
        "                continue;",
        "            }",
        "            let byte = icon.data[src_row + (rx >> 1)];",
        "            let n = if (rx & 1) == 0 { byte >> 4 } else { byte & 0x0f };",
        "            if n == 15 {",
        "                fb_row.add(px as usize).write_volatile(color);",
        "            } else if n > 0 {",
        "                let p = fb_row.add(px as usize);",
        "                p.write_volatile(blend_rgb565(p.read_volatile(), color, n * 17));",
        "            }",
        "        }",
        "    }",
        "}",
        "",
    ]

    total = 0
    for name, sz, fn in ICONS:
        w, h, data = render_icon(sz, fn)
        total += len(data)
        out.append(f"static {name}_DATA: &[u8] = &[")
        out.append(fmt_bytes(data))
        out.append("];")
        out.append(f"pub static {name}: IconA4 = IconA4 {{ w: {w}, h: {h}, data: {name}_DATA }};")
        out.append("")

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text("\n".join(out))
    print(f"Generated {len(ICONS)} clean-room A4 vector icons ({total:,} bytes) -> {args.out}")


if __name__ == "__main__":
    main()
