use crate::mmio::MmioState;
use unicorn_engine::Unicorn;

pub(super) fn dma_to_cpu_addr(addr: u32) -> u64 {
    // Inverse of firmware's 0x100ddbf0 SDMA bus alias translation (+0x0400_0000).
    let a = if (0x1400_0000..0x1800_0000).contains(&addr)
        || (0x3c00_0000..0x4000_0000).contains(&addr)
    {
        addr - 0x0400_0000
    } else {
        addr
    };
    a as u64
}

pub(super) fn execute_sdma2(uc: &mut Unicorn<()>, mm: &MmioState, ctl: u32, dst: u32, src: u32, len: u32) {
    let dst_cpu = dma_to_cpu_addr(dst);
    let src_cpu = dma_to_cpu_addr(src);
    let n = (len as usize).min(2 * 1024 * 1024);
    if dst_cpu == 0 || n == 0 {
        return;
    }
    if (ctl & 0x0100_0000) == 0 && src != 0 {
        // Memory-to-memory copy (src may be SDMA-aliased PSRAM/NOR).
        if let Ok(buf) = uc.mem_read_as_vec(src_cpu, n) {
            let _ = uc.mem_write(dst_cpu, &buf);
        }
    } else if (ctl & 0x0100_0000) != 0 {
        // Solid fill using color registers written at 0x4007_8d00..0x4007_8d08.
        let c0 = mm.regs.get(&0x4007_8d00).copied().unwrap_or(0) as u32;
        let fill = vec![(c0 & 0xff) as u8; n];
        let _ = uc.mem_write(dst_cpu, &fill);
    }
}

pub(super) fn composite_de_frame(
    uc: &mut Unicorn<()>,
    mm: &MmioState,
    wb_addr: u64,
    wb_stride: u32,
    fill_pos: u32,
    fill_size: u32,
    fill_color: u32,
    ctl: u32,
) {
    let stride = if wb_stride == 0 { 466 * 2 } else { wb_stride as usize };
    let fw = (fill_size & 0xffff) as usize + 1;
    let fh = ((fill_size >> 16) & 0xffff) as usize + 1;
    let fx = (fill_pos & 0xffff) as usize;
    let fy = ((fill_pos >> 16) & 0xffff) as usize;
    // DE_CTL bit 5 (0x20) = color fill enable (confirmed at 0x101f6f54 / 0x101f727c).
    // On ATS3085S DE, color_fill_pos/size X width is in 32-bit (2x RGB565) word units:
    // e.g. 0x009a_00e8 -> (0xe8 + 1) * 4 = 932 bytes = 466 RGB565 pixels (wb_stride = 0x3a4).
    // fill_color is packed RGB565 pair (e.g. 0x1082_1082 = #101010); 0x0000_0000 clears to black.
    if (ctl & (1 << 5)) != 0 && fill_size != 0 && fw * 2 <= 466 && fh <= 466 {
        let px_word = fill_color.to_le_bytes();
        let mut row = vec![0u8; fw * 4];
        for c in row.chunks_exact_mut(4) {
            c.copy_from_slice(&px_word);
        }
        for y in 0..fh {
            let addr = wb_addr + ((fy + y) * stride + fx * 4) as u64;
            let _ = uc.mem_write(addr, &row);
        }
    }
    // DE_CTL bits 25/26/27 (0x02/0x04/0x08 << 24) = l0/l1/l2 enable.
    // Also handle single-layer direct blit mode (ctl & 0x0e00_0000 == 0, ctl & 0x20 == 0, rt_ctl == 0x80)
    // where l2 holds a direct source image (e.g. 40x40 RGB565 icon in language_view).
    let direct_l2 = (ctl & 0x0e00_0000) == 0 && (ctl & (1 << 5)) == 0;
    for (en_bit, base) in [
        (1u32 << 25, 0x4006_c100u64),
        (1u32 << 26, 0x4006_c200u64),
        (1u32 << 27, 0x4006_c700u64),
    ] {
        if (ctl & en_bit) == 0 && !(direct_l2 && base == 0x4006_c700) {
            continue;
        }
        let l_raw = mm.regs.get(&(base + 0x08)).copied().unwrap_or(0) as u32;
        let l_size = mm.regs.get(&(base + 0x04)).copied().unwrap_or(0) as u32;
        if l_raw == 0 || l_size == 0 {
            continue;
        }
        let l_addr = dma_to_cpu_addr(l_raw);
        let l_pos = mm.regs.get(&(base + 0x00)).copied().unwrap_or(0) as u32;
        let l_stride = mm.regs.get(&(base + 0x0c)).copied().unwrap_or(0) as usize;
        let l_len = mm.regs.get(&(base + 0x10)).copied().unwrap_or(0) as usize;
        let l_def = mm.regs.get(&(base + 0x1c)).copied().unwrap_or(0) as u32;
        let lx = (l_pos & 0xffff) as usize;
        let ly = ((l_pos >> 16) & 0xffff) as usize;
        let lw = (l_size & 0xffff) as usize + 1;
        let lh = ((l_size >> 16) & 0xffff) as usize + 1;
        if lw == 0 || lh == 0 || lw > 466 || lh > 466 {
            continue;
        }
        // When a layer points directly at the writeback destination buffer, it is the
        // background operand for blending the next layer on top — do not re-interpret it.
        if l_addr == wb_addr {
            continue;
        }
        let px_count = lw * lh;
        let dr_def = ((l_def >> 16) & 0xff) as u32;
        let dg_def = ((l_def >> 8) & 0xff) as u32;
        let db_def = (l_def & 0xff) as u32;
        let def_565 = (((dr_def >> 3) << 11) | ((dg_def >> 2) << 5) | (db_def >> 3)) as u16;
        let copy_bytes = (lw * 2).min(stride);

        let blend_565 = |dst_p: u16, sr: u32, sg: u32, sb: u32, a: u32| -> u16 {
            if a == 0 {
                return dst_p;
            }
            if a == 255 {
                return ((sr << 11) | (sg << 5) | sb) as u16;
            }
            let dr = ((dst_p >> 11) & 0x1f) as u32;
            let dg = ((dst_p >> 5) & 0x3f) as u32;
            let db = (dst_p & 0x1f) as u32;
            let inv = 255 - a;
            let rr = (sr * a + dr * inv) / 255;
            let rg = (sg * a + dg * inv) / 255;
            let rb = (sb * a + db * inv) / 255;
            ((rr << 11) | (rg << 5) | rb) as u16
        };

        let is_a1 = l_len > 0 && l_len <= (px_count + 7) / 8 + 1 && l_stride <= (lw + 7) / 8;
        let is_a8 = !is_a1 && ((l_len == px_count) || (l_stride == lw && l_def != 0));

        if is_a1 {
            // Packed 1-bit MSB-first font glyph mask tinted with l_def_color (0x00RRGGBB).
            let bit_len = (px_count + 7) / 8;
            if let Ok(bits) = uc.mem_read_as_vec(l_addr, bit_len) {
                let sr = dr_def >> 3;
                let sg = dg_def >> 2;
                let sb = db_def >> 3;
                for y in 0..lh {
                    let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                    let mut dst_row = uc
                        .mem_read_as_vec(dst_addr, copy_bytes)
                        .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                    for x in 0..lw.min(copy_bytes / 2) {
                        let bi = y * lw + x;
                        let set = ((bits[bi >> 3] >> (7 - (bi & 7))) & 1) != 0;
                        if set {
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&def_565.to_le_bytes());
                            let _ = (sr, sg, sb);
                        }
                    }
                    let _ = uc.mem_write(dst_addr, &dst_row);
                }
            }
        } else if is_a8 {
            // 8-bit alpha mask tinted with l_def_color (0x00RRGGBB).
            let sr = dr_def >> 3;
            let sg = dg_def >> 2;
            let sb = db_def >> 3;
            let row_str = if l_stride == 0 { lw } else { l_stride };
            for y in 0..lh {
                if let Ok(src_row) = uc.mem_read_as_vec(l_addr + (y * row_str) as u64, lw) {
                    let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                    let mut dst_row = uc
                        .mem_read_as_vec(dst_addr, copy_bytes)
                        .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                    for x in 0..lw.min(copy_bytes / 2) {
                        let a = src_row[x] as u32;
                        if a == 0 {
                            continue;
                        }
                        let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                        let out_p = blend_565(d, sr, sg, sb, a);
                        dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                    }
                    let _ = uc.mem_write(dst_addr, &dst_row);
                }
            }
        } else if l_stride > 0 {
            let bpp = if l_stride >= lw * 4 {
                4
            } else if l_stride >= lw * 3 {
                3
            } else {
                2
            };
            for y in 0..lh {
                if let Ok(src_row) = uc.mem_read_as_vec(l_addr + (y * l_stride) as u64, lw * bpp) {
                    let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                    if bpp == 2 {
                        let _ = uc.mem_write(dst_addr, &src_row[..copy_bytes.min(src_row.len())]);
                    } else if bpp == 3 {
                        // ARGB8565: RGB565 LE + A8 at [x*3 + 2]
                        let mut dst_row = uc
                            .mem_read_as_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let p = u16::from_le_bytes([src_row[x * 3], src_row[x * 3 + 1]]);
                            let a = src_row[x * 3 + 2] as u32;
                            if a == 0 {
                                continue;
                            }
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(
                                d,
                                ((p >> 11) & 0x1f) as u32,
                                ((p >> 5) & 0x3f) as u32,
                                (p & 0x1f) as u32,
                                a,
                            );
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.mem_write(dst_addr, &dst_row);
                    } else {
                        let mut dst_row = uc
                            .mem_read_as_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|_| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let b = (src_row[x * 4] as u32) >> 3;
                            let g = (src_row[x * 4 + 1] as u32) >> 2;
                            let r = (src_row[x * 4 + 2] as u32) >> 3;
                            let a = src_row[x * 4 + 3] as u32;
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(d, r, g, b, a);
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.mem_write(dst_addr, &dst_row);
                    }
                }
            }
        }
    }
}


pub(super) fn decode_rgb565_to_rgba(raw: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; width * height * 4];
    let cx = (width as f32) * 0.5;
    let cy = (height as f32) * 0.5;
    let r_sq = cx * cx;
    for y in 0..height {
        let dy = (y as f32 + 0.5) - cy;
        for x in 0..width {
            let dx = (x as f32 + 0.5) - cx;
            let idx = y * width + x;
            let out = idx * 4;
            if dx * dx + dy * dy > r_sq {
                rgba[out + 3] = 0;
                continue;
            }
            let p = u16::from_le_bytes([raw[idx * 2], raw[idx * 2 + 1]]);
            rgba[out] = (((p >> 11) & 0x1f) as u32 * 255 / 31) as u8;
            rgba[out + 1] = (((p >> 5) & 0x3f) as u32 * 255 / 63) as u8;
            rgba[out + 2] = ((p & 0x1f) as u32 * 255 / 31) as u8;
            rgba[out + 3] = 255;
        }
    }
    rgba
}

