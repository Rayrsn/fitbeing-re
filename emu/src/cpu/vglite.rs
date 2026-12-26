//! Minimal Vivante VGLite 64-bit command-buffer parser & telemetry tracker.
//!
//! Consumes `(cmd_addr, qword_count)` submissions captured from `VG_CMD_BUFFER_ADDR`
//! (`0x4007_0500`) and `VG_CMD_BUFFER_CTRL` (`0x4007_0504`) over `SharedBus`.

#![allow(dead_code)]

use super::bus::SharedBus;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum VgCmd {
    /// `0x00` — end of command buffer (stops GPU)
    End,
    /// `0x01` — load `count` consecutive 32-bit state registers starting at `addr`
    State { addr: u16, count: u16 },
    /// `0x02` — stall / sync
    Stall { from: u8, to: u8 },
    /// `0x03` — return from nested command buffer call
    Return,
    /// `0x05` — draw / blit primitive
    Draw { count: u32 },
    /// `0x06` — call nested command buffer
    Call { target: u32, qwords: u16 },
    /// `0x07` — wait / semaphore
    Wait { raw_hi: u32 },
    /// `0x08` — event / interrupt trigger
    Event { event_id: u8 },
    /// Unrecognized opcode word pair
    Unknown { opcode: u8, w0: u32, w1: u32 },
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct VgCmdSummary {
    pub cmds: usize,
    pub states: usize,
    pub draws: usize,
    pub events: usize,
    pub stalls: usize,
    pub pixels_written: usize,
    pub ended: bool,
    /// Shadowed 32-bit Vivante state registers written by `STATE` (`0x01`) commands.
    pub state_regs: BTreeMap<u16, u32>,
    pub parsed: Vec<VgCmd>,
}

// Logical register keys used by VGLite solid-fill / path-fill execution when shadowed via STATE.
const VG_STATE_DST_ADDR: u16 = 0x0a10;
const VG_STATE_DST_STRIDE: u16 = 0x0a11;
const VG_STATE_DST_SIZE: u16 = 0x0a12; // packed: (height << 16) | width
const VG_STATE_CLEAR_COLOR: u16 = 0x0a13;
const VG_STATE_PATH_ADDR: u16 = 0x0a14;
const VG_STATE_PATH_BYTES: u16 = 0x0a15;
// Optional 3x2 affine transform matrix stored as FP32 bits: [m00, m01, m02, m10, m11, m12].
const VG_STATE_MAT_00: u16 = 0x0a16;
const VG_STATE_MAT_12: u16 = 0x0a1b;
// Nonzero enables 4x vertical-supersampled scanline anti-aliasing on vector path fills.
const VG_STATE_AA_ENABLE: u16 = 0x0a1c;
// Optional source-buffer blit descriptors (RGB565=0, ARGB8888=1).
const VG_STATE_SRC_ADDR: u16 = 0x0a1d;
const VG_STATE_SRC_STRIDE: u16 = 0x0a1e;
const VG_STATE_SRC_FMT: u16 = 0x0a1f;
// Optional gradient descriptors: MODE 1=linear (P0..P3 = x0,y0,x1,y1), 2=radial (P0..P2 = cx,cy,r).
const VG_STATE_GRAD_MODE: u16 = 0x0a20;
const VG_STATE_GRAD_P0: u16 = 0x0a21;
const VG_STATE_GRAD_P1: u16 = 0x0a22;
const VG_STATE_GRAD_P2: u16 = 0x0a23;
const VG_STATE_GRAD_P3: u16 = 0x0a24;
const VG_STATE_GRAD_COLOR0: u16 = 0x0a25;
const VG_STATE_GRAD_COLOR1: u16 = 0x0a26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VgSrcFormat {
    Rgb565,
    Argb8888,
}

// Vivante VGLite path opcodes (`vg_lite_path_t`, FP32 coordinate variant).
const VLC_OP_END: u8 = 0x00;
const VLC_OP_CLOSE: u8 = 0x01;
const VLC_OP_MOVE: u8 = 0x02;
const VLC_OP_LINE: u8 = 0x04;
const VLC_OP_QUAD: u8 = 0x06;
const VLC_OP_CUBIC: u8 = 0x08;

/// Parses and executes a VGLite command buffer directly over `SharedBus`, shadowing `STATE`
/// registers, following nested `CALL`/`RETURN` sub-buffers (max depth 4), and executing
/// solid-color RGB565 fills on each `DRAW` (`0x05`) command using the live state at that point.
pub(super) fn execute_vglite_submission(bus: &SharedBus, cmd_addr: u32, qwords: u32) -> Option<VgCmdSummary> {
    let mut sum = VgCmdSummary::default();
    if cmd_addr == 0 || qwords == 0 {
        return None;
    }
    exec_cmdbuf_recursive(bus, cmd_addr, qwords, 0, &mut sum)?;
    Some(sum)
}

fn exec_cmdbuf_recursive(
    bus: &SharedBus,
    cmd_addr: u32,
    qwords: u32,
    depth: usize,
    sum: &mut VgCmdSummary,
) -> Option<()> {
    const MAX_DEPTH: usize = 4;
    if depth > MAX_DEPTH || cmd_addr == 0 || qwords == 0 {
        return None;
    }
    let max_qw = (qwords as usize).min(4096);
    let buf = bus.mem_read_vec(cmd_addr as u64, max_qw * 8)?;
    let mut i = 0usize;
    while i < max_qw {
        let off = i * 8;
        let w0 = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        let w1 = u32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
        let op = ((w0 >> 27) & 0x1f) as u8;
        sum.cmds += 1;
        let cmd = match op {
            0x00 => {
                sum.ended = true;
                VgCmd::End
            }
            0x01 => {
                let count = ((w0 >> 16) & 0x03ff).max(1) as u16;
                let addr = (w0 & 0xffff) as u16;
                sum.states += count as usize;
                if sum.state_regs.len() < 256 {
                    sum.state_regs.insert(addr, w1);
                    let mut reg = addr.wrapping_add(1);
                    let mut rem = (count as usize).saturating_sub(1);
                    let mut qi = i + 1;
                    while rem > 0 && qi < max_qw {
                        let po = qi * 8;
                        let pw0 = u32::from_le_bytes(buf[po..po + 4].try_into().unwrap());
                        sum.state_regs.insert(reg, pw0);
                        reg = reg.wrapping_add(1);
                        rem -= 1;
                        if rem > 0 {
                            let pw1 = u32::from_le_bytes(buf[po + 4..po + 8].try_into().unwrap());
                            sum.state_regs.insert(reg, pw1);
                            reg = reg.wrapping_add(1);
                            rem -= 1;
                        }
                        qi += 1;
                    }
                }
                i += (count as usize) / 2;
                VgCmd::State { addr, count }
            }
            0x02 => {
                sum.stalls += 1;
                VgCmd::Stall {
                    from: (w1 & 0x1f) as u8,
                    to: ((w1 >> 8) & 0x1f) as u8,
                }
            }
            0x03 => {
                if sum.parsed.len() < 32 {
                    sum.parsed.push(VgCmd::Return);
                }
                return Some(());
            }
            0x05 => {
                sum.draws += 1;
                let dst = sum.state_regs.get(&VG_STATE_DST_ADDR).copied().unwrap_or(0);
                let stride = sum.state_regs.get(&VG_STATE_DST_STRIDE).copied().unwrap_or(0);
                let sz = sum.state_regs.get(&VG_STATE_DST_SIZE).copied().unwrap_or(0);
                let color = sum.state_regs.get(&VG_STATE_CLEAR_COLOR).copied().unwrap_or(0);
                let w = sz & 0xffff;
                let h = sz >> 16;
                if (0x3800_0000..0x3880_0000).contains(&dst) && w > 0 && h > 0 && w <= 466 && h <= 466 {
                    let path_addr = sum.state_regs.get(&VG_STATE_PATH_ADDR).copied().unwrap_or(0);
                    let path_bytes = sum.state_regs.get(&VG_STATE_PATH_BYTES).copied().unwrap_or(0);
                    if path_addr != 0 && path_bytes > 0 {
                        let plen = (path_bytes as usize).min(64 * 1024);
                        if let Some(praw) = bus.mem_read_vec(path_addr as u64, plen) {
                            let has_mat = (VG_STATE_MAT_00..=VG_STATE_MAT_12)
                                .any(|k| sum.state_regs.contains_key(&k));
                            let mat = if has_mat {
                                let rf = |k: u16, def: f32| -> f32 {
                                    sum.state_regs
                                        .get(&k)
                                        .map(|&bits| f32::from_bits(bits))
                                        .unwrap_or(def)
                                };
                                Some([
                                    rf(0x0a16, 1.0),
                                    rf(0x0a17, 0.0),
                                    rf(0x0a18, 0.0),
                                    rf(0x0a19, 0.0),
                                    rf(0x0a1a, 1.0),
                                    rf(0x0a1b, 0.0),
                                ])
                            } else {
                                None
                            };
                            let aa = sum.state_regs.get(&VG_STATE_AA_ENABLE).copied().unwrap_or(0) != 0;
                            sum.pixels_written += exec_path_fill_transformed_rgb565(
                                bus, dst, stride, w, h, color, &praw, mat, aa,
                            );
                        }
                    } else if let (Some(&src_addr), Some(&src_stride)) = (
                        sum.state_regs.get(&VG_STATE_SRC_ADDR),
                        sum.state_regs.get(&VG_STATE_SRC_STRIDE),
                    ) {
                        let fmt = if sum.state_regs.get(&VG_STATE_SRC_FMT).copied().unwrap_or(0) == 1 {
                            VgSrcFormat::Argb8888
                        } else {
                            VgSrcFormat::Rgb565
                        };
                        sum.pixels_written +=
                            exec_blit_rgb565(bus, src_addr, src_stride, fmt, dst, stride, 0, 0, w, h);
                    } else if let Some(&gmode) = sum.state_regs.get(&VG_STATE_GRAD_MODE) {
                        let rf = |k: u16| -> f32 {
                            sum.state_regs.get(&k).map(|&b| f32::from_bits(b)).unwrap_or(0.0)
                        };
                        let c0 = sum.state_regs.get(&VG_STATE_GRAD_COLOR0).copied().unwrap_or(color);
                        let c1 = sum.state_regs.get(&VG_STATE_GRAD_COLOR1).copied().unwrap_or(color);
                        if gmode == 1 {
                            sum.pixels_written += exec_linear_gradient_rgb565(
                                bus, dst, stride, w, h,
                                rf(VG_STATE_GRAD_P0), rf(VG_STATE_GRAD_P1),
                                rf(VG_STATE_GRAD_P2), rf(VG_STATE_GRAD_P3),
                                c0, c1,
                            );
                        } else if gmode == 2 {
                            sum.pixels_written += exec_radial_gradient_rgb565(
                                bus, dst, stride, w, h,
                                rf(VG_STATE_GRAD_P0), rf(VG_STATE_GRAD_P1),
                                rf(VG_STATE_GRAD_P2),
                                c0, c1,
                            );
                        }
                    } else {
                        sum.pixels_written += exec_solid_fill_rgb565(bus, dst, stride, w, h, color);
                    }
                }
                VgCmd::Draw { count: w0 & 0x07ff_ffff }
            }
            0x06 => {
                let sub_qw = (w0 & 0xffff) as u32;
                let _ = exec_cmdbuf_recursive(bus, w1, sub_qw, depth + 1, sum);
                VgCmd::Call {
                    target: w1,
                    qwords: sub_qw as u16,
                }
            }
            0x07 => VgCmd::Wait { raw_hi: w1 },
            0x08 => {
                sum.events += 1;
                VgCmd::Event { event_id: (w1 & 0x1f) as u8 }
            }
            _ => VgCmd::Unknown { opcode: op, w0, w1 },
        };
        if sum.parsed.len() < 32 {
            sum.parsed.push(cmd);
        }
        if sum.ended {
            break;
        }
        i += 1;
    }
    Some(())
}

/// Parses up to `qwords` 64-bit Vivante VGLite command pairs from `buf`.
pub(super) fn parse_vglite_cmdbuf(buf: &[u8], qwords: usize) -> VgCmdSummary {
    let mut sum = VgCmdSummary::default();
    let max_qw = qwords.min(buf.len() / 8).min(4096);
    let mut i = 0usize;
    while i < max_qw {
        let off = i * 8;
        let w0 = u32::from_le_bytes(buf[off..off + 4].try_into().unwrap());
        let w1 = u32::from_le_bytes(buf[off + 4..off + 8].try_into().unwrap());
        // Vivante VG_LITE top nibble encodes command type in bits [31:27] (5-bit op) or [31:28].
        let op = ((w0 >> 27) & 0x1f) as u8;
        sum.cmds += 1;
        let cmd = match op {
            0x00 => {
                sum.ended = true;
                VgCmd::End
            }
            0x01 => {
                let count = ((w0 >> 16) & 0x03ff).max(1) as u16;
                let addr = (w0 & 0xffff) as u16;
                sum.states += count as usize;
                // Record inline word 1, then each trailing payload qword pair.
                if sum.state_regs.len() < 256 {
                    sum.state_regs.insert(addr, w1);
                    let mut reg = addr.wrapping_add(1);
                    let mut rem = (count as usize).saturating_sub(1);
                    let mut qi = i + 1;
                    while rem > 0 && qi < max_qw {
                        let po = qi * 8;
                        let pw0 = u32::from_le_bytes(buf[po..po + 4].try_into().unwrap());
                        sum.state_regs.insert(reg, pw0);
                        reg = reg.wrapping_add(1);
                        rem -= 1;
                        if rem > 0 {
                            let pw1 = u32::from_le_bytes(buf[po + 4..po + 8].try_into().unwrap());
                            sum.state_regs.insert(reg, pw1);
                            reg = reg.wrapping_add(1);
                            rem -= 1;
                        }
                        qi += 1;
                    }
                }
                // Consume extra qwords carrying remaining state words (ceiling division by 2).
                let skip = (count as usize) / 2;
                i += skip;
                VgCmd::State { addr, count }
            }
            0x02 => {
                sum.stalls += 1;
                VgCmd::Stall {
                    from: (w1 & 0x1f) as u8,
                    to: ((w1 >> 8) & 0x1f) as u8,
                }
            }
            0x03 => VgCmd::Return,
            0x05 => {
                sum.draws += 1;
                VgCmd::Draw { count: w0 & 0x07ff_ffff }
            }
            0x06 => VgCmd::Call {
                target: w1,
                qwords: (w0 & 0xffff) as u16,
            },
            0x07 => VgCmd::Wait { raw_hi: w1 },
            0x08 => {
                sum.events += 1;
                VgCmd::Event { event_id: (w1 & 0x1f) as u8 }
            }
            _ => VgCmd::Unknown { opcode: op, w0, w1 },
        };
        if sum.parsed.len() < 32 {
            sum.parsed.push(cmd);
        }
        if sum.ended {
            break;
        }
        i += 1;
    }
    sum
}

/// Reads and parses a VGLite command buffer directly from `SharedBus`.
pub(super) fn inspect_vglite_submission(bus: &SharedBus, cmd_addr: u32, qwords: u32) -> Option<VgCmdSummary> {
    let n = (qwords as usize).min(4096);
    if cmd_addr == 0 || n == 0 {
        return None;
    }
    let raw = bus.mem_read_vec(cmd_addr as u64, n * 8)?;
    Some(parse_vglite_cmdbuf(&raw, n))
}

/// Alpha-blends an ARGB8888 color over an RGB565 pixel.
#[inline]
fn blend_argb_over_rgb565(dst: u16, color_argb: u32) -> u16 {
    let a = (color_argb >> 24) & 0xff;
    if a == 0 {
        return dst;
    }
    let sr = (color_argb >> 16) & 0xff;
    let sg = (color_argb >> 8) & 0xff;
    let sb = color_argb & 0xff;
    if a == 0xff {
        return (((sr >> 3) << 11) | ((sg >> 2) << 5) | (sb >> 3)) as u16;
    }
    let dr = (((dst >> 11) & 0x1f) as u32) * 255 / 31;
    let dg = (((dst >> 5) & 0x3f) as u32) * 255 / 63;
    let db = ((dst & 0x1f) as u32) * 255 / 31;
    let inv = 255 - a;
    let r = (sr * a + dr * inv + 127) / 255;
    let g = (sg * a + dg * inv + 127) / 255;
    let b = (sb * a + db * inv + 127) / 255;
    (((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)) as u16
}

/// Executes a minimal solid-color RGB565 rectangular fill (with optional alpha-over blending)
/// described by shadowed VGLite `STATE` registers `(dst_addr, dst_stride, w, h, argb_color)`.
pub(super) fn exec_solid_fill_rgb565(
    bus: &SharedBus,
    dst_addr: u32,
    dst_stride: u32,
    w: u32,
    h: u32,
    color_argb: u32,
) -> usize {
    let width = (w as usize).min(466);
    let height = (h as usize).min(466);
    let stride = dst_stride as usize;
    let alpha = (color_argb >> 24) & 0xff;
    if dst_addr == 0 || width == 0 || height == 0 || stride < width * 2 || alpha == 0 {
        return 0;
    }
    let mut written = 0usize;
    if alpha == 0xff {
        let px = blend_argb_over_rgb565(0, color_argb);
        let mut row = vec![0u8; width * 2];
        for c in row.chunks_exact_mut(2) {
            c.copy_from_slice(&px.to_le_bytes());
        }
        for y in 0..height {
            let addr = dst_addr as u64 + (y * stride) as u64;
            if bus.mem_write(addr, &row) {
                written += width;
            }
        }
    } else {
        for y in 0..height {
            let addr = dst_addr as u64 + (y * stride) as u64;
            if let Some(mut row) = bus.mem_read_vec(addr, width * 2) {
                for c in row.chunks_exact_mut(2) {
                    let dst = u16::from_le_bytes([c[0], c[1]]);
                    c.copy_from_slice(&blend_argb_over_rgb565(dst, color_argb).to_le_bytes());
                }
                if bus.mem_write(addr, &row) {
                    written += width;
                }
            }
        }
    }
    written
}

/// Decodes FP32 Vivante `VGLite` path commands (`MOVE_TO`, `LINE_TO`, `QUAD_TO`, `CUBIC_TO`,
/// `CLOSE_PATH`, `END`) into closed subpaths of `(x, y)` vertices, flattening Bezier curves.
pub(super) fn decode_vglite_path_fp32(raw: &[u8]) -> Vec<Vec<(f32, f32)>> {
    let mut subpaths: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let mut off = 0usize;
    let rd_f32 = |buf: &[u8], o: usize| -> f32 {
        f32::from_le_bytes(buf[o..o + 4].try_into().unwrap())
    };
    while off + 4 <= raw.len() {
        let op = (u32::from_le_bytes(raw[off..off + 4].try_into().unwrap()) & 0xff) as u8;
        off += 4;
        match op {
            VLC_OP_END => break,
            VLC_OP_CLOSE => {
                if cur.len() >= 3 {
                    subpaths.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
            }
            VLC_OP_MOVE => {
                if off + 8 > raw.len() {
                    break;
                }
                if cur.len() >= 3 {
                    subpaths.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                cur.push((rd_f32(raw, off), rd_f32(raw, off + 4)));
                off += 8;
            }
            VLC_OP_LINE => {
                if off + 8 > raw.len() {
                    break;
                }
                cur.push((rd_f32(raw, off), rd_f32(raw, off + 4)));
                off += 8;
            }
            VLC_OP_QUAD => {
                if off + 16 > raw.len() {
                    break;
                }
                let (cx, cy) = (rd_f32(raw, off), rd_f32(raw, off + 4));
                let (ex, ey) = (rd_f32(raw, off + 8), rd_f32(raw, off + 12));
                off += 16;
                let (x0, y0) = cur.last().copied().unwrap_or((ex, ey));
                const SEGS: usize = 8;
                for s in 1..=SEGS {
                    let t = s as f32 / SEGS as f32;
                    let mt = 1.0 - t;
                    let x = mt * mt * x0 + 2.0 * mt * t * cx + t * t * ex;
                    let y = mt * mt * y0 + 2.0 * mt * t * cy + t * t * ey;
                    cur.push((x, y));
                }
            }
            VLC_OP_CUBIC => {
                if off + 24 > raw.len() {
                    break;
                }
                let (c1x, c1y) = (rd_f32(raw, off), rd_f32(raw, off + 4));
                let (c2x, c2y) = (rd_f32(raw, off + 8), rd_f32(raw, off + 12));
                let (ex, ey) = (rd_f32(raw, off + 16), rd_f32(raw, off + 20));
                off += 24;
                let (x0, y0) = cur.last().copied().unwrap_or((ex, ey));
                const SEGS: usize = 12;
                for s in 1..=SEGS {
                    let t = s as f32 / SEGS as f32;
                    let mt = 1.0 - t;
                    let x = mt * mt * mt * x0
                        + 3.0 * mt * mt * t * c1x
                        + 3.0 * mt * t * t * c2x
                        + t * t * t * ex;
                    let y = mt * mt * mt * y0
                        + 3.0 * mt * mt * t * c1y
                        + 3.0 * mt * t * t * c2y
                        + t * t * t * ey;
                    cur.push((x, y));
                }
            }
            _ => break,
        }
    }
    if cur.len() >= 3 {
        subpaths.push(cur);
    }
    subpaths
}

/// Applies a 2D affine matrix `[m00, m01, m02, m10, m11, m12]` to every vertex.
pub(super) fn apply_affine_transform(subpaths: &mut [Vec<(f32, f32)>], mat: [f32; 6]) {
    let [m00, m01, m02, m10, m11, m12] = mat;
    for poly in subpaths.iter_mut() {
        for (x, y) in poly.iter_mut() {
            let nx = m00 * *x + m01 * *y + m02;
            let ny = m10 * *x + m11 * *y + m12;
            *x = nx;
            *y = ny;
        }
    }
}

/// Even-odd scanline polygon rasterizer (with optional alpha-over blending) for decoded FP32
/// `VGLite` paths into an RGB565 destination buffer over `SharedBus`.
pub(super) fn exec_path_fill_rgb565(
    bus: &SharedBus,
    dst_addr: u32,
    dst_stride: u32,
    w: u32,
    h: u32,
    color_argb: u32,
    path_raw: &[u8],
) -> usize {
    exec_path_fill_transformed_rgb565(bus, dst_addr, dst_stride, w, h, color_argb, path_raw, None, false)
}

/// Even-odd scanline polygon rasterizer supporting optional 2D affine transform and 4x vertical
/// supersampled anti-aliasing (`cov / 4` blended over RGB565).
/// Note: gradients and textured source-buffer blits are not yet implemented.
pub(super) fn exec_path_fill_transformed_rgb565(
    bus: &SharedBus,
    dst_addr: u32,
    dst_stride: u32,
    w: u32,
    h: u32,
    color_argb: u32,
    path_raw: &[u8],
    mat: Option<[f32; 6]>,
    aa: bool,
) -> usize {
    let width = (w as usize).min(466);
    let height = (h as usize).min(466);
    let stride = dst_stride as usize;
    let alpha = (color_argb >> 24) & 0xff;
    if dst_addr == 0 || width == 0 || height == 0 || stride < width * 2 || alpha == 0 {
        return 0;
    }
    let mut subpaths = decode_vglite_path_fp32(path_raw);
    if subpaths.is_empty() {
        return 0;
    }
    if let Some(m) = mat {
        apply_affine_transform(&mut subpaths, m);
    }
    let mut xs: Vec<f32> = Vec::new();
    let collect_xs = |py: f32, out: &mut Vec<f32>| {
        out.clear();
        for poly in &subpaths {
            let n = poly.len();
            for i in 0..n {
                let (x0, y0) = poly[i];
                let (x1, y1) = poly[(i + 1) % n];
                if (y0 <= py && y1 > py) || (y1 <= py && y0 > py) {
                    let t = (py - y0) / (y1 - y0);
                    out.push(x0 + t * (x1 - x0));
                }
            }
        }
        out.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    };

    let mut written = 0usize;
    if aa {
        const SUB_Y: [f32; 4] = [0.125, 0.375, 0.625, 0.875];
        let rgb = color_argb & 0x00ff_ffff;
        let mut cov = vec![0u8; width];
        for y in 0..height {
            cov.fill(0);
            let mut any = false;
            for &sy in &SUB_Y {
                collect_xs(y as f32 + sy, &mut xs);
                if xs.len() < 2 {
                    continue;
                }
                for pair in xs.chunks_exact(2) {
                    let x_start = (pair[0] - 0.5).ceil().max(0.0) as usize;
                    let x_end = (pair[1] - 0.5).floor().min((width - 1) as f32) as usize;
                    if x_start <= x_end && x_start < width {
                        any = true;
                        for slot in &mut cov[x_start..=x_end] {
                            *slot = slot.saturating_add(1);
                        }
                    }
                }
            }
            if !any {
                continue;
            }
            let addr = dst_addr as u64 + (y * stride) as u64;
            if let Some(mut row) = bus.mem_read_vec(addr, width * 2) {
                for (x, &c) in cov.iter().enumerate() {
                    if c == 0 {
                        continue;
                    }
                    let eff_a = (alpha * (c as u32) + 2) / 4;
                    let o = x * 2;
                    let dst = u16::from_le_bytes([row[o], row[o + 1]]);
                    let out = blend_argb_over_rgb565(dst, (eff_a << 24) | rgb);
                    row[o..o + 2].copy_from_slice(&out.to_le_bytes());
                    written += 1;
                }
                let _ = bus.mem_write(addr, &row);
            }
        }
        return written;
    }

    let solid_px_le = blend_argb_over_rgb565(0, color_argb).to_le_bytes();
    for y in 0..height {
        collect_xs(y as f32 + 0.5, &mut xs);
        if xs.len() < 2 {
            continue;
        }
        for pair in xs.chunks_exact(2) {
            let x_start = (pair[0] - 0.5).ceil().max(0.0) as usize;
            let x_end = (pair[1] - 0.5).floor().min((width - 1) as f32) as usize;
            if x_start > x_end || x_start >= width {
                continue;
            }
            let span_len = x_end - x_start + 1;
            let addr = dst_addr as u64 + (y * stride + x_start * 2) as u64;
            if alpha == 0xff {
                let mut span = vec![0u8; span_len * 2];
                for c in span.chunks_exact_mut(2) {
                    c.copy_from_slice(&solid_px_le);
                }
                if bus.mem_write(addr, &span) {
                    written += span_len;
                }
            } else if let Some(mut span) = bus.mem_read_vec(addr, span_len * 2) {
                for c in span.chunks_exact_mut(2) {
                    let dst = u16::from_le_bytes([c[0], c[1]]);
                    c.copy_from_slice(&blend_argb_over_rgb565(dst, color_argb).to_le_bytes());
                }
                if bus.mem_write(addr, &span) {
                    written += span_len;
                }
            }
        }
    }
    written
}

/// Renders a two-stop linear ARGB8888 gradient along `(x0, y0) -> (x1, y1)` blended over an
/// RGB565 destination buffer on `SharedBus`.
pub(super) fn exec_linear_gradient_rgb565(
    bus: &SharedBus,
    dst_addr: u32,
    dst_stride: u32,
    w: u32,
    h: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color0: u32,
    color1: u32,
) -> usize {
    let width = (w as usize).min(466);
    let height = (h as usize).min(466);
    let stride = dst_stride as usize;
    if dst_addr == 0 || width == 0 || height == 0 || stride < width * 2 {
        return 0;
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len_sq = (dx * dx + dy * dy).max(1e-6);
    let lerp_ch = |shift: u32, t: f32| -> u32 {
        let c0 = ((color0 >> shift) & 0xff) as f32;
        let c1 = ((color1 >> shift) & 0xff) as f32;
        (c0 + (c1 - c0) * t).round().clamp(0.0, 255.0) as u32
    };
    let mut written = 0usize;
    for y in 0..height {
        let addr = dst_addr as u64 + (y * stride) as u64;
        if let Some(mut row) = bus.mem_read_vec(addr, width * 2) {
            let py = y as f32 + 0.5;
            for x in 0..width {
                let px = x as f32 + 0.5;
                let t = (((px - x0) * dx + (py - y0) * dy) / len_sq).clamp(0.0, 1.0);
                let argb = (lerp_ch(24, t) << 24)
                    | (lerp_ch(16, t) << 16)
                    | (lerp_ch(8, t) << 8)
                    | lerp_ch(0, t);
                let o = x * 2;
                let dst = u16::from_le_bytes([row[o], row[o + 1]]);
                row[o..o + 2].copy_from_slice(&blend_argb_over_rgb565(dst, argb).to_le_bytes());
                written += 1;
            }
            let _ = bus.mem_write(addr, &row);
        }
    }
    written
}

/// Renders a two-stop radial ARGB8888 gradient centered at `(cx, cy)` with radius `radius`
/// blended over an RGB565 destination buffer on `SharedBus`.
#[allow(clippy::too_many_arguments)]
pub(super) fn exec_radial_gradient_rgb565(
    bus: &SharedBus,
    dst_addr: u32,
    dst_stride: u32,
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    color0: u32,
    color1: u32,
) -> usize {
    let width = (w as usize).min(466);
    let height = (h as usize).min(466);
    let stride = dst_stride as usize;
    if dst_addr == 0 || width == 0 || height == 0 || stride < width * 2 {
        return 0;
    }
    let inv_r = 1.0 / radius.max(1e-3);
    let lerp_ch = |shift: u32, t: f32| -> u32 {
        let c0 = ((color0 >> shift) & 0xff) as f32;
        let c1 = ((color1 >> shift) & 0xff) as f32;
        (c0 + (c1 - c0) * t).round().clamp(0.0, 255.0) as u32
    };
    let mut written = 0usize;
    for y in 0..height {
        let addr = dst_addr as u64 + (y * stride) as u64;
        if let Some(mut row) = bus.mem_read_vec(addr, width * 2) {
            let dy = (y as f32 + 0.5) - cy;
            for x in 0..width {
                let dx = (x as f32 + 0.5) - cx;
                let t = ((dx * dx + dy * dy).sqrt() * inv_r).clamp(0.0, 1.0);
                let argb = (lerp_ch(24, t) << 24)
                    | (lerp_ch(16, t) << 16)
                    | (lerp_ch(8, t) << 8)
                    | lerp_ch(0, t);
                let o = x * 2;
                let dst = u16::from_le_bytes([row[o], row[o + 1]]);
                row[o..o + 2].copy_from_slice(&blend_argb_over_rgb565(dst, argb).to_le_bytes());
                written += 1;
            }
            let _ = bus.mem_write(addr, &row);
        }
    }
    written
}

/// Blits an `RGB565` (opaque copy) or `ARGB8888` (alpha-over blend) source rectangle from
/// `SharedBus` into an `RGB565` destination buffer at `(dst_x, dst_y)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn exec_blit_rgb565(
    bus: &SharedBus,
    src_addr: u32,
    src_stride: u32,
    src_fmt: VgSrcFormat,
    dst_addr: u32,
    dst_stride: u32,
    dst_x: u32,
    dst_y: u32,
    w: u32,
    h: u32,
) -> usize {
    let width = (w as usize).min(466);
    let height = (h as usize).min(466);
    let bpp = match src_fmt {
        VgSrcFormat::Rgb565 => 2usize,
        VgSrcFormat::Argb8888 => 4usize,
    };
    if src_addr == 0
        || dst_addr == 0
        || width == 0
        || height == 0
        || (src_stride as usize) < width * bpp
        || (dst_stride as usize) < (dst_x as usize + width) * 2
    {
        return 0;
    }
    let mut written = 0usize;
    for y in 0..height {
        let s_addr = src_addr as u64 + (y * src_stride as usize) as u64;
        let d_addr = dst_addr as u64 + ((dst_y as usize + y) * dst_stride as usize + dst_x as usize * 2) as u64;
        let Some(src_row) = bus.mem_read_vec(s_addr, width * bpp) else {
            continue;
        };
        match src_fmt {
            VgSrcFormat::Rgb565 => {
                if bus.mem_write(d_addr, &src_row) {
                    written += width;
                }
            }
            VgSrcFormat::Argb8888 => {
                if let Some(mut dst_row) = bus.mem_read_vec(d_addr, width * 2) {
                    for x in 0..width {
                        let so = x * 4;
                        let do_ = x * 2;
                        let argb = u32::from_le_bytes(src_row[so..so + 4].try_into().unwrap());
                        let dst = u16::from_le_bytes([dst_row[do_], dst_row[do_ + 1]]);
                        dst_row[do_..do_ + 2]
                            .copy_from_slice(&blend_argb_over_rgb565(dst, argb).to_le_bytes());
                        written += 1;
                    }
                    let _ = bus.mem_write(d_addr, &dst_row);
                }
            }
        }
    }
    written
}

#[cfg(test)]
#[path = "vglite_tests.rs"]
mod tests;
