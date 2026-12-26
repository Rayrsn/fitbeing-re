#!/usr/bin/env python3
"""Generate packed A4 (4-bit alpha, 2 px/byte) anti-aliased Inter font atlases for krono-os.

Uses Inter v4.1 (SIL Open Font License 1.1) with 4x supersampling + area downsample
for razor-sharp typography on the 466x466 AMOLED display without runtime FPU/FreeType.

Usage:
    python3 scripts/gen_font_atlas.py --font-dir /tmp/opencode/inter --out os/src/gfx/font_aa.rs
"""
from __future__ import annotations

import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

PRINTABLE_ASCII = [chr(c) for c in range(32, 127)]
DIGIT_SET = list("0123456789:.- %+·/°")

FONT_SPECS = [
    # (rust_name, ttf_filename, px_size, chars, tabular_digits)
    ("FONT_DISPLAY_84", "Inter-Light.ttf", 84, list("0123456789:."), True),
    ("FONT_METRIC_52", "Inter-SemiBold.ttf", 52, list("0123456789:.-% "), True),
    ("FONT_CLOCK_SM_40", "Inter-Medium.ttf", 40, list("0123456789:."), True),
    ("FONT_TITLE_26", "Inter-SemiBold.ttf", 26, PRINTABLE_ASCII, True),
    ("FONT_BODY_19", "Inter-Medium.ttf", 19, PRINTABLE_ASCII, True),
    ("FONT_CAPTION_14", "Inter-Medium.ttf", 14, PRINTABLE_ASCII, True),
]


def pack_a4(img_l: Image.Image) -> bytes:
    """Packs an 8-bit grayscale PIL image into 4-bit alpha (high nibble = even x)."""
    w, h = img_l.size
    raw = img_l.tobytes()
    out = bytearray()
    for y in range(h):
        row = y * w
        for x in range(0, w, 2):
            p0 = min(15, (raw[row + x] + 8) // 17)
            if x + 1 < w:
                p1 = min(15, (raw[row + x + 1] + 8) // 17)
            else:
                p1 = 0
            out.append((p0 << 4) | p1)
    return bytes(out)


def render_font(ttf_path: Path, px_size: int, chars: list[str], tabular_digits: bool):
    ss = 2  # 2x supersample (Pillow FreeType is already smoothly antialiased)
    font = ImageFont.truetype(str(ttf_path), px_size * ss)
    ascent_ss, descent_ss = font.getmetrics()
    ascent = (ascent_ss + ss - 1) // ss
    descent = (descent_ss + ss - 1) // ss
    line_height = ascent + descent

    # Compute uniform advance for digits if requested (prevents jitter on clocks/timers!)
    digit_adv_ss = 0
    if tabular_digits:
        for d in "0123456789":
            adv = font.getlength(d)
            if adv > digit_adv_ss:
                digit_adv_ss = adv

    glyphs = []
    atlas = bytearray()

    for ch in chars:
        code = ord(ch)
        adv_ss = digit_adv_ss if (tabular_digits and ch.isdigit()) else font.getlength(ch)
        advance = max(1, round(adv_ss / ss))
        bbox = font.getbbox(ch, anchor="ls")
        if ch == " " or bbox is None:
            glyphs.append((code, 0, 0, 0, 0, advance, len(atlas), 0))
            continue
        x0, y0, x1, y1 = bbox
        # Pad by 1 supersampled pixel on each side for clean rounding
        pad = ss
        cw = max(1, (x1 - x0) + pad * 2)
        ch_px = max(1, (y1 - y0) + pad * 2)
        canvas = Image.new("L", (cw, ch_px), 0)
        draw = ImageDraw.Draw(canvas)
        draw.text((-x0 + pad, -y0 + pad), ch, fill=255, font=font, anchor="ls")

        # Downsample cleanly to target resolution
        tw = max(1, (cw + ss - 1) // ss)
        th = max(1, (ch_px + ss - 1) // ss)
        # Ensure canvas matches exact multiple before BOX resize
        pad_r = tw * ss - cw
        pad_b = th * ss - ch_px
        if pad_r > 0 or pad_b > 0:
            aligned = Image.new("L", (tw * ss, th * ss), 0)
            aligned.paste(canvas, (0, 0))
            canvas = aligned
        small = canvas.resize((tw, th), Image.Resampling.BOX)

        # Slightly boost faint edge contrast? No, linear BOX keeps Inter's crisp stems exact.
        packed = pack_a4(small)
        offset = len(atlas)
        atlas.extend(packed)

        draw_x = round((x0 - pad) / ss)
        draw_y = round((y0 - pad) / ss)  # relative to baseline (negative = above)
        # Center tabular digits horizontally within their uniform cell
        if tabular_digits and ch.isdigit():
            nat_adv = font.getlength(ch) / ss
            draw_x += round((advance - nat_adv) * 0.5)
        glyphs.append((code, tw, th, draw_x, draw_y, advance, offset, len(packed)))

    return {
        "px_size": px_size,
        "ascent": ascent,
        "descent": descent,
        "line_height": line_height,
        "glyphs": glyphs,
        "atlas": bytes(atlas),
    }


def fmt_bytes(data: bytes, indent: str = "    ") -> str:
    lines = []
    for i in range(0, len(data), 16):
        chunk = ", ".join(f"0x{b:02x}" for b in data[i : i + 16])
        lines.append(f"{indent}{chunk},")
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--font-dir", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()

    out_parts = [
        "//! Clean-room packed A4 (4-bit alpha) anti-aliased **Inter v4.1** font atlases.",
        "//! Font license: SIL Open Font License 1.1 (Inter by Rasmus Andersson).",
        "//! Generated by `scripts/gen_font_atlas.py` — zero firmware assets.",
        "",
        "#![allow(dead_code)]",
        "",
        "use super::prim::blend_rgb565;",
        "use crate::hal::{FB_HEIGHT, FB_WIDTH};",
        "",
        "#[derive(Clone, Copy)]",
        "pub struct AaGlyph {",
        "    pub code: u8,",
        "    pub w: u8,",
        "    pub h: u8,",
        "    pub x_off: i8,",
        "    pub y_off: i8,",
        "    pub advance: u8,",
        "    pub offset: u32,",
        "}",
        "",
        "#[derive(Clone, Copy)]",
        "pub struct AaFont {",
        "    pub ascent: i16,",
        "    pub descent: i16,",
        "    pub line_height: i16,",
        "    pub glyphs: &'static [AaGlyph],",
        "    pub atlas: &'static [u8],",
        "}",
        "",
        "impl AaFont {",
        "    #[inline]",
        "    pub fn glyph(&self, ch: u8) -> Option<&'static AaGlyph> {",
        "        // Binary search (glyph table is strictly sorted by ASCII code).",
        "        let mut lo = 0usize;",
        "        let mut hi = self.glyphs.len();",
        "        while lo < hi {",
        "            let mid = (lo + hi) / 2;",
        "            let c = self.glyphs[mid].code;",
        "            if c == ch {",
        "                return Some(&self.glyphs[mid]);",
        "            } else if c < ch {",
        "                lo = mid + 1;",
        "            } else {",
        "                hi = mid;",
        "            }",
        "        }",
        "        None",
        "    }",
        "}",
        "",
    ]

    total_bytes = 0
    for rust_name, ttf_name, px_size, chars, tab in FONT_SPECS:
        ttf = args.font_dir / ttf_name
        data = render_font(ttf, px_size, sorted(set(chars), key=ord), tab)
        total_bytes += len(data["atlas"])
        print(
            f"  {rust_name:18s} {ttf_name:18s} {px_size:2d}px  "
            f"{len(data['glyphs']):3d} glyphs  {len(data['atlas']):6d} B"
        )
        g_name = f"{rust_name}_GLYPHS"
        a_name = f"{rust_name}_ATLAS"
        out_parts.append(f"static {g_name}: &[AaGlyph] = &[")
        for code, w, h, xo, yo, adv, off, _sz in data["glyphs"]:
            out_parts.append(
                f"    AaGlyph {{ code: {code}, w: {w}, h: {h}, x_off: {xo}, y_off: {yo}, advance: {adv}, offset: {off} }},"
            )
        out_parts.append("];")
        out_parts.append(f"static {a_name}: &[u8] = &[")
        out_parts.append(fmt_bytes(data["atlas"]))
        out_parts.append("];")
        out_parts.append(f"pub static {rust_name}: AaFont = AaFont {{")
        out_parts.append(f"    ascent: {data['ascent']},")
        out_parts.append(f"    descent: {data['descent']},")
        out_parts.append(f"    line_height: {data['line_height']},")
        out_parts.append(f"    glyphs: {g_name},")
        out_parts.append(f"    atlas: {a_name},")
        out_parts.append("};")
        out_parts.append("")

    # Fast rendering & measurement functions
    out_parts.extend([
        "/// Measures the horizontal advance width (in px) of `s` with optional letter-spacing `tracking`.",
        "pub fn measure_str_aa(font: &AaFont, s: &[u8], tracking: i32) -> i32 {",
        "    if s.is_empty() {",
        "        return 0;",
        "    }",
        "    let mut w = 0i32;",
        "    for (i, &b) in s.iter().enumerate() {",
        "        if let Some(g) = font.glyph(b) {",
        "            w += g.advance as i32;",
        "            if i + 1 < s.len() {",
        "                w += tracking;",
        "            }",
        "        }",
        "    }",
        "    w",
        "}",
        "",
        "/// Draws `s` using `font` with baseline at `baseline_y` and left edge at `x`.",
        "pub unsafe fn draw_str_aa(",
        "    fb: *mut u16,",
        "    font: &AaFont,",
        "    x: i32,",
        "    baseline_y: i32,",
        "    s: &[u8],",
        "    color: u16,",
        "    tracking: i32,",
        ") {",
        "    let mut pen_x = x;",
        "    let w_lim = FB_WIDTH as i32;",
        "    let h_lim = FB_HEIGHT as i32;",
        "    for &b in s {",
        "        let Some(g) = font.glyph(b) else {",
        "            continue;",
        "        };",
        "        let gw = g.w as usize;",
        "        let gh = g.h as usize;",
        "        if gw > 0 && gh > 0 {",
        "            let gx0 = pen_x + g.x_off as i32;",
        "            let gy0 = baseline_y + g.y_off as i32;",
        "            let stride = (gw + 1) / 2;",
        "            let base_off = g.offset as usize;",
        "            for ry in 0..gh {",
        "                let py = gy0 + ry as i32;",
        "                if py < 0 || py >= h_lim {",
        "                    continue;",
        "                }",
        "                let fb_row = fb.add((py as usize) * FB_WIDTH);",
        "                let g_row = base_off + ry * stride;",
        "                for rx in 0..gw {",
        "                    let px = gx0 + rx as i32;",
        "                    if px < 0 || px >= w_lim {",
        "                        continue;",
        "                    }",
        "                    let byte = font.atlas[g_row + (rx >> 1)];",
        "                    let n = if (rx & 1) == 0 { byte >> 4 } else { byte & 0x0f };",
        "                    if n == 15 {",
        "                        fb_row.add(px as usize).write_volatile(color);",
        "                    } else if n > 0 {",
        "                        let a = n * 17;",
        "                        let p = fb_row.add(px as usize);",
        "                        p.write_volatile(blend_rgb565(p.read_volatile(), color, a));",
        "                    }",
        "                }",
        "            }",
        "        }",
        "        pen_x += g.advance as i32 + tracking;",
        "    }",
        "}",
        "",
        "/// Draws `s` horizontally centered at `cx` and vertically centered on `cy` (cap-height centered).",
        "pub unsafe fn draw_str_aa_centered(",
        "    fb: *mut u16,",
        "    font: &AaFont,",
        "    cx: i32,",
        "    cy: i32,",
        "    s: &[u8],",
        "    color: u16,",
        "    tracking: i32,",
        ") {",
        "    let tw = measure_str_aa(font, s, tracking);",
        "    // Visual cap-height center (~0.72 * ascent above baseline)",
        "    let cap_h = ((font.ascent as i32) * 72) / 100;",
        "    let baseline_y = cy + cap_h / 2;",
        "    draw_str_aa(fb, font, cx - tw / 2, baseline_y, s, color, tracking);",
        "}",
        "",
    ])

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text("\n".join(out_parts))
    print(f"Total packed A4 font atlas: {total_bytes:,} bytes ({total_bytes / 1024:.1f} KiB) -> {args.out}")


if __name__ == "__main__":
    main()
