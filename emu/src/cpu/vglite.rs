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

// Logical register keys used by VGLite solid-fill / clear execution when shadowed via STATE.
const VG_STATE_DST_ADDR: u16 = 0x0a10;
const VG_STATE_DST_STRIDE: u16 = 0x0a11;
const VG_STATE_DST_SIZE: u16 = 0x0a12; // packed: (height << 16) | width
const VG_STATE_CLEAR_COLOR: u16 = 0x0a13;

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
                    sum.pixels_written += exec_solid_fill_rgb565(bus, dst, stride, w, h, color);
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

/// Executes a minimal solid-color RGB565 rectangular fill described by shadowed VGLite
/// `STATE` registers `(dst_addr, dst_stride, w, h, argb_color)` over `SharedBus`.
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
    if dst_addr == 0 || width == 0 || height == 0 || stride < width * 2 {
        return 0;
    }
    let r = ((color_argb >> 16) & 0xff) >> 3;
    let g = ((color_argb >> 8) & 0xff) >> 2;
    let b = (color_argb & 0xff) >> 3;
    let px = ((r << 11) | (g << 5) | b) as u16;
    let mut row = vec![0u8; width * 2];
    for c in row.chunks_exact_mut(2) {
        c.copy_from_slice(&px.to_le_bytes());
    }
    let mut written = 0usize;
    for y in 0..height {
        let addr = dst_addr as u64 + (y * stride) as u64;
        if bus.mem_write(addr, &row) {
            written += width;
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_state_draw_event_and_end_qwords() {
        let mut buf = Vec::new();
        let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
            v.extend_from_slice(&w0.to_le_bytes());
            v.extend_from_slice(&w1.to_le_bytes());
        };
        // STATE addr=0x0a10, count=3 (1 inline word + 1 extra qword skipped)
        push_qw(&mut buf, (0x01 << 27) | (3 << 16) | 0x0a10, 0x1111_1111);
        push_qw(&mut buf, 0x2222_2222, 0x3333_3333);
        // DRAW count=4
        push_qw(&mut buf, (0x05 << 27) | 4, 0);
        // EVENT id=2
        push_qw(&mut buf, 0x08 << 27, 2);
        // END
        push_qw(&mut buf, 0x00, 0);
        // Trailing garbage after END must not be parsed
        push_qw(&mut buf, 0x05 << 27, 0);

        let sum = parse_vglite_cmdbuf(&buf, 6);
        assert!(sum.ended);
        assert_eq!(sum.states, 3);
        assert_eq!(sum.state_regs.get(&0x0a10), Some(&0x1111_1111));
        assert_eq!(sum.state_regs.get(&0x0a11), Some(&0x2222_2222));
        assert_eq!(sum.state_regs.get(&0x0a12), Some(&0x3333_3333));
        assert_eq!(sum.draws, 1);
        assert_eq!(sum.events, 1);
        assert_eq!(sum.cmds, 4);
        assert_eq!(sum.parsed[0], VgCmd::State { addr: 0x0a10, count: 3 });
        assert_eq!(sum.parsed[1], VgCmd::Draw { count: 4 });
        assert_eq!(sum.parsed[2], VgCmd::Event { event_id: 2 });
        assert_eq!(sum.parsed[3], VgCmd::End);
    }

    #[test]
    fn exec_solid_fill_rgb565_writes_expected_pixels_to_shared_bus() {
        let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
        let fb = 0x3800_1000u32;
        let px_count = exec_solid_fill_rgb565(&bus, fb, 8, 4, 2, 0xffff_0000);
        assert_eq!(px_count, 8);
        let mut out = [0u8; 16];
        assert!(bus.mem_read(fb as u64, &mut out));
        for chunk in out.chunks_exact(2) {
            assert_eq!(u16::from_le_bytes([chunk[0], chunk[1]]), 0xf800);
        }
    }

    #[test]
    fn execute_vglite_submission_runs_state_and_draw_fill() {
        let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
        let cmd_addr = 0x3800_0400u32;
        let fb = 0x3800_2000u32;
        let mut buf = Vec::new();
        let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
            v.extend_from_slice(&w0.to_le_bytes());
            v.extend_from_slice(&w1.to_le_bytes());
        };
        // STATE 4 regs starting at 0x0a10: dst, stride, (h<<16)|w, argb_color (green)
        push_qw(&mut buf, (0x01 << 27) | (4 << 16) | 0x0a10, fb);
        push_qw(&mut buf, 8, (2 << 16) | 4);
        push_qw(&mut buf, 0xff00_ff00, 0);
        // DRAW
        push_qw(&mut buf, (0x05 << 27) | 1, 0);
        // END
        push_qw(&mut buf, 0x00, 0);
        assert!(bus.mem_write(cmd_addr as u64, &buf));

        let sum = execute_vglite_submission(&bus, cmd_addr, (buf.len() / 8) as u32).expect("exec");
        assert!(sum.ended);
        assert_eq!(sum.draws, 1);
        assert_eq!(sum.pixels_written, 8);
        let mut out = [0u8; 16];
        assert!(bus.mem_read(fb as u64, &mut out));
        for chunk in out.chunks_exact(2) {
            assert_eq!(u16::from_le_bytes([chunk[0], chunk[1]]), 0x07e0);
        }
    }

    #[test]
    fn execute_vglite_follows_nested_call_and_return_and_multi_draw() {
        let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
        let main_cmd = 0x3800_0400u32;
        let sub_cmd = 0x3800_0800u32;
        let fb_a = 0x3800_2000u32;
        let fb_b = 0x3800_2100u32;
        let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
            v.extend_from_slice(&w0.to_le_bytes());
            v.extend_from_slice(&w1.to_le_bytes());
        };

        // Sub-buffer: DRAW current state, then RETURN.
        let mut sub = Vec::new();
        push_qw(&mut sub, (0x05 << 27) | 1, 0);
        push_qw(&mut sub, 0x03 << 27, 0);
        assert!(bus.mem_write(sub_cmd as u64, &sub));

        // Main buffer: set blue rect at fb_a -> CALL sub -> re-color red at fb_b -> DRAW -> END.
        let mut main = Vec::new();
        push_qw(&mut main, (0x01 << 27) | (4 << 16) | 0x0a10, fb_a);
        push_qw(&mut main, 4, (2 << 16) | 2);
        push_qw(&mut main, 0xff00_00ff, 0); // blue -> RGB565 0x001f
        push_qw(&mut main, (0x06 << 27) | 2, sub_cmd);
        push_qw(&mut main, (0x01 << 27) | (1 << 16) | 0x0a10, fb_b);
        push_qw(&mut main, (0x01 << 27) | (1 << 16) | 0x0a13, 0xffff_0000); // red -> 0xf800
        push_qw(&mut main, (0x05 << 27) | 1, 0);
        push_qw(&mut main, 0x00, 0);
        assert!(bus.mem_write(main_cmd as u64, &main));

        let sum = execute_vglite_submission(&bus, main_cmd, (main.len() / 8) as u32).expect("exec");
        assert!(sum.ended);
        assert_eq!(sum.draws, 2);
        assert_eq!(sum.pixels_written, 8);
        let mut out_a = [0u8; 8];
        let mut out_b = [0u8; 8];
        assert!(bus.mem_read(fb_a as u64, &mut out_a));
        assert!(bus.mem_read(fb_b as u64, &mut out_b));
        for c in out_a.chunks_exact(2) {
            assert_eq!(u16::from_le_bytes([c[0], c[1]]), 0x001f);
        }
        for c in out_b.chunks_exact(2) {
            assert_eq!(u16::from_le_bytes([c[0], c[1]]), 0xf800);
        }
    }
}
