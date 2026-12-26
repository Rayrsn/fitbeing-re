use chrono::{Datelike, Local, Timelike};
use image::{imageops::FilterType, RgbaImage};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const FACE_SIZE: usize = 466;
const DEFAULT_FACE_REL: &str = "stock/002_bymm_1023_03";

#[derive(Debug, Clone)]
pub struct WatchFaceEntry {
    pub label: String,
    pub path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct CatalogEntry {
    name: Option<String>,
    #[serde(rename = "fileName")]
    file_name: Option<String>,
    folder: Option<String>,
    category: Option<String>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct DialConfig {
    #[serde(default)]
    describe_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    item: Vec<DialItem>,
}

#[derive(Debug, Deserialize)]
struct DialItem {
    #[serde(default)]
    widget: String,
    #[serde(default, rename = "type")]
    item_type: String,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default)]
    w: i32,
    #[serde(default)]
    h: i32,
    #[serde(default)]
    font: Option<String>,
    #[serde(default)]
    array_img: Option<String>,
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    display_opa: Option<u32>,
    #[serde(default)]
    min_numwidth: Option<usize>,
    #[serde(default)]
    count: Option<usize>,
    #[serde(default)]
    align: Option<String>,
}

enum LoadedFace {
    DialSprites {
        config: DialConfig,
        sprites: HashMap<String, RgbaImage>,
    },
    PreviewImage(RgbaImage),
    ProceduralFallback,
}

pub struct WatchFaceManager {
    pub faces: Vec<WatchFaceEntry>,
    pub selected_idx: usize,
    loaded: LoadedFace,
}

impl WatchFaceManager {
    pub fn discover(ota_path: &Path, explicit_face: Option<&Path>) -> Self {
        let mut faces: Vec<WatchFaceEntry> = Vec::new();
        let root = find_watchfaces_root(ota_path);

        if let Some(dir) = explicit_face {
            if dir.exists() {
                let name = dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Custom Face");
                faces.push(WatchFaceEntry {
                    label: format!("{name} (Selected)"),
                    path: dir.to_path_buf(),
                });
            }
        }

        if let Some(wf_root) = root {
            let default_dir = wf_root.join(DEFAULT_FACE_REL);
            if default_dir.exists() && !faces.iter().any(|f| f.path == default_dir) {
                faces.push(WatchFaceEntry {
                    label: String::from("Dynamic 1 (Default · bymm_1023_03)"),
                    path: default_dir.clone(),
                });
            }

            let catalog_path = wf_root.join("catalog.json");
            if let Ok(raw) = fs::read_to_string(&catalog_path) {
                if let Ok(entries) = serde_json::from_str::<Vec<CatalogEntry>>(&raw) {
                    for entry in entries {
                        let Some(folder) = entry.folder else { continue };
                        let full = wf_root.join(&folder);
                        if !full.exists() || faces.iter().any(|f| f.path == full) {
                            continue;
                        }
                        let base_name = entry
                            .name
                            .or(entry.file_name)
                            .unwrap_or_else(|| folder.clone());
                        let cat = entry.category.unwrap_or_default();
                        let label = if cat.is_empty() {
                            base_name
                        } else {
                            format!("{base_name} [{cat}]")
                        };
                        faces.push(WatchFaceEntry { label, path: full });
                    }
                }
            }
        }

        if faces.is_empty() {
            faces.push(WatchFaceEntry {
                label: String::from("Dynamic 1 (Built-in Fallback)"),
                path: PathBuf::new(),
            });
        }

        let loaded = load_face_dir(&faces[0].path);
        Self {
            faces,
            selected_idx: 0,
            loaded,
        }
    }

    pub fn select(&mut self, idx: usize) {
        if idx >= self.faces.len() || idx == self.selected_idx {
            return;
        }
        self.selected_idx = idx;
        self.loaded = load_face_dir(&self.faces[idx].path);
    }

    pub fn active_label(&self) -> &str {
        self.faces
            .get(self.selected_idx)
            .map(|f| f.label.as_str())
            .unwrap_or("Dynamic 1")
    }

    pub fn render_frame_rgba(&self, dimmed: bool, battery_pct: u8) -> Vec<u8> {
        let now = Local::now();
        let mut buf = vec![0u8; FACE_SIZE * FACE_SIZE * 4];
        fill_oled_circle(&mut buf);

        match &self.loaded {
            LoadedFace::DialSprites { config, sprites } => {
                let hour = now.hour();
                let minute = now.minute();
                let day = now.day();
                let month0 = now.month0() as usize;
                let weekday0 = now.weekday().num_days_from_monday() as usize;

                for item in &config.item {
                    let is_time = item.item_type == "hour" || item.item_type == "min";
                    if dimmed && !is_time {
                        continue;
                    }
                    let base_opa = item.display_opa.unwrap_or(100).min(100) as f32 / 100.0;
                    let opa = if dimmed { base_opa * 0.48 } else { base_opa };
                    let tint = parse_hex_color(item.color.as_deref());

                    match item.widget.as_str() {
                        "text" => {
                            let val = match item.item_type.as_str() {
                                "hour" => hour,
                                "min" => minute,
                                "day" => day,
                                "month" => month0 as u32 + 1,
                                _ => continue,
                            };
                            let Some(font_dir) = item.font.as_deref() else {
                                continue;
                            };
                            let width = item.min_numwidth.unwrap_or(1);
                            let s = format!("{val:0width$}");
                            let mut imgs: Vec<&RgbaImage> = Vec::with_capacity(s.len());
                            for ch in s.chars() {
                                if let Some(d) = ch.to_digit(10) {
                                    let key = format!("{font_dir}/{font_dir}_{d}_8888.png");
                                    if let Some(img) = sprites.get(&key) {
                                        imgs.push(img);
                                    }
                                }
                            }
                            if imgs.is_empty() {
                                continue;
                            }
                            let total_w: i32 = imgs.iter().map(|i| i.width() as i32).sum();
                            let start_x = match item.align.as_deref() {
                                Some("left") => item.x,
                                Some("right") => item.x + item.w - total_w,
                                _ => item.x + (item.w - total_w) / 2,
                            };
                            let mut cx = start_x;
                            for img in imgs {
                                let cy = item.y + (item.h - img.height() as i32) / 2;
                                blit_sprite(&mut buf, img, cx, cy, tint, opa);
                                cx += img.width() as i32;
                            }
                        }
                        "array" => {
                            let Some(arr_dir) = item.array_img.as_deref() else {
                                continue;
                            };
                            let max_count = item.count.unwrap_or(1).max(1);
                            let idx = match item.item_type.as_str() {
                                "week" => weekday0 % max_count,
                                "month" => month0 % max_count,
                                "batarray" => {
                                    let pct = battery_pct.min(100) as usize;
                                    ((pct * (max_count - 1) + 50) / 100).min(max_count - 1)
                                }
                                _ => 0,
                            };
                            let key = format!("{arr_dir}/{arr_dir}_{idx}_8888.png");
                            if let Some(img) = sprites.get(&key) {
                                let dx = item.x + (item.w - img.width() as i32) / 2;
                                let dy = item.y + (item.h - img.height() as i32) / 2;
                                blit_sprite(&mut buf, img, dx, dy, tint, opa);
                            }
                        }
                        "icon" => {
                            let Some(pic) = item.picture.as_deref() else {
                                continue;
                            };
                            if let Some(img) = sprites.get(pic) {
                                let dx = item.x + (item.w - img.width() as i32) / 2;
                                let dy = item.y + (item.h - img.height() as i32) / 2;
                                blit_sprite(&mut buf, img, dx, dy, tint, opa);
                            }
                        }
                        _ => {}
                    }
                }
            }
            LoadedFace::PreviewImage(img) => {
                let opa = if dimmed { 0.45 } else { 1.0 };
                blit_sprite(&mut buf, img, 0, 0, None, opa);
            }
            LoadedFace::ProceduralFallback => {
                let lime = (0xD9u8, 0xFFu8, 0x74u8);
                let opa = if dimmed { 0.45 } else { 1.0 };
                let hh = format!("{:02}", now.hour());
                let mm = format!("{:02}", now.minute());
                draw_block_digits(&mut buf, &hh, 95, 96, 12, lime, opa);
                draw_block_digits(&mut buf, &mm, 95, 246, 12, lime, opa * 0.62);
                if !dimmed {
                    let filled = (battery_pct.min(100) as usize * 10) / 100;
                    for i in 0..10 {
                        let x0 = 148 + i * 17;
                        let cell_opa = if i < filled { 1.0 } else { 0.22 };
                        fill_rect(&mut buf, x0, 410, 12, 22, lime, cell_opa);
                    }
                }
            }
        }

        // Keep corners strictly transparent outside the circular AMOLED
        apply_circle_mask(&mut buf);
        buf
    }

    #[cfg(test)]
    pub fn is_using_sprites(&self) -> bool {
        matches!(self.loaded, LoadedFace::DialSprites { .. })
    }

    #[cfg(test)]
    pub fn dial_title(&self) -> Option<&str> {
        match &self.loaded {
            LoadedFace::DialSprites { config, .. } => {
                config.describe_name.as_deref().or(config.name.as_deref())
            }
            _ => None,
        }
    }
}

fn find_watchfaces_root(ota_path: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = ota_path.parent() {
        candidates.push(p.join("watchfaces"));
        if let Some(p2) = p.parent() {
            candidates.push(p2.join("watchfaces"));
            if let Some(p3) = p2.parent() {
                candidates.push(p3.join("watchfaces"));
                if let Some(p4) = p3.parent() {
                    candidates.push(p4.join("watchfaces"));
                }
            }
        }
    }
    candidates.push(PathBuf::from("watchfaces"));
    candidates.push(PathBuf::from("../watchfaces"));
    candidates.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../watchfaces")));

    candidates
        .into_iter()
        .find(|p| p.is_dir() && (p.join("catalog.json").exists() || p.join(DEFAULT_FACE_REL).exists()))
}

fn load_face_dir(dir: &Path) -> LoadedFace {
    if dir.as_os_str().is_empty() || !dir.exists() {
        return LoadedFace::ProceduralFallback;
    }

    let fw_dir = if dir.join("extracted/firmware/dial.json").exists() {
        dir.join("extracted/firmware")
    } else if dir.join("dial.json").exists() {
        dir.to_path_buf()
    } else {
        PathBuf::new()
    };

    if !fw_dir.as_os_str().is_empty() {
        if let Ok(raw) = fs::read_to_string(fw_dir.join("dial.json")) {
            if let Ok(config) = serde_json::from_str::<DialConfig>(&raw) {
                let mut sprites: HashMap<String, RgbaImage> = HashMap::new();
                for item in &config.item {
                    match item.widget.as_str() {
                        "text" => {
                            if let Some(font_dir) = item.font.as_deref() {
                                for d in 0..10 {
                                    let rel = format!("{font_dir}/{font_dir}_{d}_8888.png");
                                    if !sprites.contains_key(&rel) {
                                        if let Ok(img) = image::open(fw_dir.join(&rel)) {
                                            sprites.insert(rel, img.to_rgba8());
                                        }
                                    }
                                }
                            }
                        }
                        "array" => {
                            if let Some(arr_dir) = item.array_img.as_deref() {
                                let count = item.count.unwrap_or(12).min(64);
                                for idx in 0..count {
                                    let rel = format!("{arr_dir}/{arr_dir}_{idx}_8888.png");
                                    if !sprites.contains_key(&rel) {
                                        if let Ok(img) = image::open(fw_dir.join(&rel)) {
                                            sprites.insert(rel, img.to_rgba8());
                                        }
                                    }
                                }
                            }
                        }
                        "icon" => {
                            if let Some(pic) = item.picture.as_deref() {
                                if !sprites.contains_key(pic) {
                                    if let Ok(img) = image::open(fw_dir.join(pic)) {
                                        sprites.insert(pic.to_string(), img.to_rgba8());
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if !sprites.is_empty() {
                    return LoadedFace::DialSprites { config, sprites };
                }
            }
        }
    }

    for candidate in [
        dir.join("preview.png"),
        dir.join("extracted/firmware/app_preview.png"),
        dir.join("extracted/firmware/preview_0565.bmp"),
    ] {
        if candidate.exists() {
            if let Ok(img) = image::open(&candidate) {
                let resized =
                    img.resize_exact(FACE_SIZE as u32, FACE_SIZE as u32, FilterType::Lanczos3);
                return LoadedFace::PreviewImage(resized.to_rgba8());
            }
        }
    }

    LoadedFace::ProceduralFallback
}

fn parse_hex_color(hex: Option<&str>) -> Option<(u8, u8, u8)> {
    let s = hex?.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some((r, g, b))
}

fn fill_oled_circle(buf: &mut [u8]) {
    let c = FACE_SIZE as f32 * 0.5;
    let r_sq = c * c;
    for y in 0..FACE_SIZE {
        let dy = y as f32 + 0.5 - c;
        for x in 0..FACE_SIZE {
            let dx = x as f32 + 0.5 - c;
            if dx * dx + dy * dy <= r_sq {
                let i = (y * FACE_SIZE + x) * 4;
                buf[i] = 0;
                buf[i + 1] = 0;
                buf[i + 2] = 0;
                buf[i + 3] = 255;
            }
        }
    }
}

fn apply_circle_mask(buf: &mut [u8]) {
    let c = FACE_SIZE as f32 * 0.5;
    let r_sq = c * c;
    for y in 0..FACE_SIZE {
        let dy = y as f32 + 0.5 - c;
        for x in 0..FACE_SIZE {
            let dx = x as f32 + 0.5 - c;
            let dist_sq = dx * dx + dy * dy;
            if dist_sq > r_sq {
                let i = (y * FACE_SIZE + x) * 4;
                buf[i + 3] = 0;
            } else if dist_sq > (c - 1.5) * (c - 1.5) {
                let alpha = (c - dist_sq.sqrt()).clamp(0.0, 1.0);
                let i = (y * FACE_SIZE + x) * 4;
                buf[i + 3] = (buf[i + 3] as f32 * alpha) as u8;
            }
        }
    }
}

fn blit_sprite(
    dst: &mut [u8],
    src: &RgbaImage,
    dx: i32,
    dy: i32,
    tint: Option<(u8, u8, u8)>,
    opa: f32,
) {
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    for sy in 0..sh {
        let ty = dy + sy;
        if ty < 0 || ty >= FACE_SIZE as i32 {
            continue;
        }
        for sx in 0..sw {
            let tx = dx + sx;
            if tx < 0 || tx >= FACE_SIZE as i32 {
                continue;
            }
            let p = src.get_pixel(sx as u32, sy as u32).0;
            let sa = (p[3] as f32 / 255.0) * opa;
            if sa <= 0.004 {
                continue;
            }
            let (sr, sg, sb) = if let Some((tr, tg, tb)) = tint {
                (
                    (p[0] as f32 * tr as f32) / 255.0,
                    (p[1] as f32 * tg as f32) / 255.0,
                    (p[2] as f32 * tb as f32) / 255.0,
                )
            } else {
                (p[0] as f32, p[1] as f32, p[2] as f32)
            };
            let idx = (ty as usize * FACE_SIZE + tx as usize) * 4;
            let inv = 1.0 - sa;
            dst[idx] = (sr * sa + dst[idx] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[idx + 1] = (sg * sa + dst[idx + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[idx + 2] = (sb * sa + dst[idx + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
            dst[idx + 3] = 255;
        }
    }
}

fn fill_rect(
    dst: &mut [u8],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    rgb: (u8, u8, u8),
    opa: f32,
) {
    let inv = 1.0 - opa;
    for y in y0..(y0 + h).min(FACE_SIZE) {
        for x in x0..(x0 + w).min(FACE_SIZE) {
            let idx = (y * FACE_SIZE + x) * 4;
            dst[idx] = (rgb.0 as f32 * opa + dst[idx] as f32 * inv) as u8;
            dst[idx + 1] = (rgb.1 as f32 * opa + dst[idx + 1] as f32 * inv) as u8;
            dst[idx + 2] = (rgb.2 as f32 * opa + dst[idx + 2] as f32 * inv) as u8;
            dst[idx + 3] = 255;
        }
    }
}

fn draw_block_digits(
    dst: &mut [u8],
    text: &str,
    x0: usize,
    y0: usize,
    scale: usize,
    rgb: (u8, u8, u8),
    opa: f32,
) {
    // Minimal 5x7 bitmaps for digits 0-9 used only in standalone fallback mode
    const GLYPHS: [[u8; 7]; 10] = [
        [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
    ];
    for (ci, ch) in text.chars().enumerate() {
        let Some(d) = ch.to_digit(10) else { continue };
        let g = GLYPHS[d as usize];
        let ox = x0 + ci * (6 * scale + 12);
        for (ry, row) in g.iter().enumerate() {
            for rx in 0..5 {
                if (row >> (4 - rx)) & 1 == 1 {
                    fill_rect(dst, ox + rx * scale, y0 + ry * scale, scale, scale, rgb, opa);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_default_dynamic1_watch_face() {
        let ota = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"));
        let mgr = WatchFaceManager::discover(ota, None);
        assert!(mgr.is_using_sprites(), "expected Dynamic 1 PNG sprites to load");
        assert_eq!(mgr.dial_title(), Some("Dynamic 1"));
        let rgba = mgr.render_frame_rgba(false, 78);
        assert_eq!(rgba.len(), FACE_SIZE * FACE_SIZE * 4);
        let lit_pixels = rgba
            .chunks_exact(4)
            .filter(|px| px[3] > 200 && (px[0] > 30 || px[1] > 30 || px[2] > 30))
            .count();
        assert!(lit_pixels > 5_000, "expected rendered watch face pixels, got {lit_pixels}");
    }
}
