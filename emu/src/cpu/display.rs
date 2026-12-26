use super::bus::SharedBus;
use super::engines::DeLayerSnapshot;
use crate::mmio::MmioState;
use unicorn_engine::Unicorn;

pub(super) trait MemBus {
    fn read_bytes(&self, addr: u64, dst: &mut [u8]) -> bool;
    fn read_vec(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        let mut v = vec![0u8; len];
        self.read_bytes(addr, &mut v).then_some(v)
    }
    fn write_bytes(&mut self, addr: u64, src: &[u8]) -> bool;
}

impl MemBus for &SharedBus {
    #[inline]
    fn read_bytes(&self, addr: u64, dst: &mut [u8]) -> bool {
        self.mem_read(addr, dst)
    }
    #[inline]
    fn read_vec(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        self.mem_read_vec(addr, len)
    }
    #[inline]
    fn write_bytes(&mut self, addr: u64, src: &[u8]) -> bool {
        self.mem_write(addr, src)
    }
}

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

pub(super) fn execute_sdma2_bus(
    bus: &SharedBus,
    ctl: u32,
    dst: u32,
    src: u32,
    len: u32,
    line_len: u32,
    line_cnt: u32,
    src_str: u32,
    dst_str: u32,
    fill_c0: u32,
) {
    let mut b = bus;
    execute_sdma2_impl(
        &mut b,
        ctl,
        dst,
        src,
        len,
        line_len as usize,
        line_cnt as usize,
        src_str as usize,
        dst_str as usize,
        fill_c0,
    );
}

fn execute_sdma2_impl<B: MemBus>(
    uc: &mut B,
    ctl: u32,
    dst: u32,
    src: u32,
    len: u32,
    line_len: usize,
    line_cnt: usize,
    src_str: usize,
    dst_str: usize,
    c0: u32,
) {
    let dst_cpu = dma_to_cpu_addr(dst);
    let src_cpu = dma_to_cpu_addr(src);
    let n = (len as usize).min(2 * 1024 * 1024);
    if dst_cpu == 0 || n == 0 {
        return;
    }
    if (ctl & 0x0100_0000) == 0 && src != 0 {
        if let Some(buf) = uc.read_vec(src_cpu, n) {
            let _ = uc.write_bytes(dst_cpu, &buf);
        }
    } else if (ctl & 0x0100_0000) != 0 && src != 0 {
        if line_len > 0 && line_cnt > 0 && line_len * line_cnt <= 2 * 1024 * 1024 {
            let src_span = (line_cnt - 1).saturating_mul(src_str).saturating_add(line_len);
            let dst_span = (line_cnt - 1).saturating_mul(dst_str).saturating_add(line_len);
            let overlap = dst_cpu < src_cpu + src_span as u64 && src_cpu < dst_cpu + dst_span as u64;
            if !overlap && src_span <= 4 * 1024 * 1024 && dst_span <= 4 * 1024 * 1024 {
                if let Some(src_buf) = uc.read_vec(src_cpu, src_span) {
                    if src_str == dst_str && line_len == dst_str {
                        let _ = uc.write_bytes(dst_cpu, &src_buf[..dst_span.min(src_buf.len())]);
                    } else if let Some(mut dst_buf) = uc.read_vec(dst_cpu, dst_span) {
                        for y in 0..line_cnt {
                            let s = y * src_str;
                            let d = y * dst_str;
                            if s + line_len <= src_buf.len() && d + line_len <= dst_buf.len() {
                                dst_buf[d..d + line_len].copy_from_slice(&src_buf[s..s + line_len]);
                            }
                        }
                        let _ = uc.write_bytes(dst_cpu, &dst_buf);
                    }
                    return;
                }
            }
            let rev = dst_cpu > src_cpu;
            let mut row = vec![0u8; line_len];
            for idx in 0..line_cnt {
                let y = if rev { line_cnt - 1 - idx } else { idx };
                if uc.read_bytes(src_cpu + (y * src_str) as u64, &mut row) {
                    let _ = uc.write_bytes(dst_cpu + (y * dst_str) as u64, &row);
                }
            }
        } else if let Some(buf) = uc.read_vec(src_cpu, n) {
            let _ = uc.write_bytes(dst_cpu, &buf);
        }
    } else if (ctl & 0x0100_0000) != 0 {
        let mut fill = vec![0u8; n];
        let pat = c0.to_le_bytes();
        for (i, b) in fill.iter_mut().enumerate() {
            *b = pat[i & 3];
        }
        let _ = uc.write_bytes(dst_cpu, &fill);
    }
}

pub(super) fn execute_de_fill_bus(
    bus: &SharedBus,
    dst_addr: u64,
    dst_stride: u32,
    size: u32,
    color: u32,
) {
    let mut b = bus;
    execute_de_fill_impl(&mut b, dst_addr, dst_stride, size, color);
}

fn execute_de_fill_impl<B: MemBus>(
    uc: &mut B,
    dst_addr: u64,
    dst_stride: u32,
    size: u32,
    color: u32,
) {
    let w = (size & 0xffff) as usize;
    let h = ((size >> 16) & 0xffff) as usize;
    let stride = if dst_stride == 0 { w * 2 } else { dst_stride as usize };
    if dst_addr == 0 || w == 0 || h == 0 || w > 466 || h > 466 {
        return;
    }
    let px = (color as u16).to_le_bytes();
    let mut row = vec![0u8; w * 2];
    for c in row.chunks_exact_mut(2) {
        c.copy_from_slice(&px);
    }
    let dst = dma_to_cpu_addr(dst_addr as u32);
    for y in 0..h {
        let _ = uc.write_bytes(dst + (y * stride) as u64, &row);
    }
}

pub(super) fn composite_de_frame_bus(
    bus: &SharedBus,
    wb_addr: u64,
    wb_stride: u32,
    fill_pos: u32,
    fill_size: u32,
    fill_color: u32,
    ctl: u32,
    ctl1: u32,
    abmp_ctl: u32,
    sc_sz: u32,
    sc_step: u32,
    sc_ph: u32,
    layers: &[DeLayerSnapshot; 3],
) {
    let mut b = bus;
    composite_de_frame_impl(
        &mut b, wb_addr, wb_stride, fill_pos, fill_size, fill_color, ctl,
        ctl1, abmp_ctl, sc_sz, sc_step, sc_ph, layers,
    );
}

fn composite_de_frame_impl<B: MemBus>(
    uc: &mut B,
    wb_addr: u64,
    wb_stride: u32,
    fill_pos: u32,
    fill_size: u32,
    fill_color: u32,
    ctl: u32,
    ctl1: u32,
    abmp_ctl: u32,
    sc_sz: u32,
    sc_step: u32,
    sc_ph: u32,
    layers: &[DeLayerSnapshot; 3],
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
            let _ = uc.write_bytes(addr, &row);
        }
    }
    // DE_CTL bits 25/26/27 (0x02/0x04/0x08 << 24) = l0/l1/l2 enable.
    // Also handle single-layer direct blit mode (ctl & 0x0e00_0000 == 0, ctl & 0x20 == 0)
    // where l2 holds a direct source image (e.g. 40x40 RGB565 icon in language_view).
    let direct_l2 = (ctl & 0x0e00_0000) == 0 && (ctl & (1 << 5)) == 0;
    for (layer_idx, en_bit) in [(0u32, 1u32 << 25), (1u32, 1u32 << 26), (2u32, 1u32 << 27)] {
        let lsnap = layers[layer_idx as usize];
        if (ctl & en_bit) == 0 && !(direct_l2 && layer_idx == 2) {
            continue;
        }
        let l_raw = lsnap.addr;
        let l_size = lsnap.size;
        if l_raw == 0 || l_size == 0 {
            continue;
        }
        let l_addr = dma_to_cpu_addr(l_raw);
        let l_pos = lsnap.pos;
        let l_stride = lsnap.stride as usize;
        let l_def = lsnap.def_color;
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
        let dr_def = ((l_def >> 16) & 0xff) as u32;
        let dg_def = ((l_def >> 8) & 0xff) as u32;
        let db_def = (l_def & 0xff) as u32;
        let sr_def = dr_def >> 3;
        let sg_def = dg_def >> 2;
        let sb_def = db_def >> 3;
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

        // Exact ATS3085S DE format decode from firmware table @ 0x101af7f4:
        //   - l2 format code: DE_CTL1 (0x4006_c024) bits [25:21]
        //   - l0/l1/l2 alpha/index sub-format: lx_abmp_ctl (0x4006_c340) bits [7:0]/[15:8]/[23:16]
        //     (0x00/0x08 = 8bpp, 0x05/0x0d = 4bpp, 0x87/0x0f = 2bpp, 0x86/0x0e = 1bpp MSB-first)
        let fmt_code = if layer_idx == 2 {
            (ctl1 >> 21) & 0x1f
        } else {
            0x00
        };
        let l_len = lsnap.len as usize;
        let abmp_sub = (abmp_ctl >> (layer_idx * 8)) & 0xff;

        match (fmt_code, abmp_sub) {
            (0x07, 0x86 | 0x82) => {
                // A1: row-padded when l_len == l_stride * lh (bitmaps/shapes), otherwise
                // continuous MSB-first bitstream (compressed glyph bitmaps like sans32).
                let row_bytes = (lw + 7) / 8;
                let row_padded = l_stride >= row_bytes && l_len == l_stride * lh;
                let out_p = ((sr_def << 11) | (sg_def << 5) | sb_def) as u16;
                if row_padded {
                    for y in 0..lh {
                        if let Some(bits) = uc.read_vec(l_addr + (y * l_stride) as u64, row_bytes) {
                            let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                            let mut dst_row = uc
                                .read_vec(dst_addr, copy_bytes)
                                .unwrap_or_else(|| vec![0u8; copy_bytes]);
                            for x in 0..lw.min(copy_bytes / 2) {
                                let set = ((bits[x >> 3] >> (7 - (x & 7))) & 1) != 0;
                                if set {
                                    dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                                }
                            }
                            let _ = uc.write_bytes(dst_addr, &dst_row);
                        }
                    }
                } else {
                    let bit_len = (lw * lh + 7) / 8;
                    if let Some(bits) = uc.read_vec(l_addr, bit_len) {
                        for y in 0..lh {
                            let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                            let mut dst_row = uc
                                .read_vec(dst_addr, copy_bytes)
                                .unwrap_or_else(|| vec![0u8; copy_bytes]);
                            for x in 0..lw.min(copy_bytes / 2) {
                                let bi = y * lw + x;
                                let set = ((bits[bi >> 3] >> (7 - (bi & 7))) & 1) != 0;
                                if set {
                                    dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                                }
                            }
                            let _ = uc.write_bytes(dst_addr, &dst_row);
                        }
                    }
                }
            }
            (0x07, 0x0e) => {
                // I1 (e.g. QR code): row-padded 1-bit MSB-first mask with palette (bit 1 = def_color, bit 0 = white).
                let row_str = if l_stride == 0 { (lw + 7) / 8 } else { l_stride };
                let row_bytes = (lw + 7) / 8;
                let fg_p = ((sr_def << 11) | (sg_def << 5) | sb_def) as u16;
                let bg_p: u16 = 0xffff;
                for y in 0..lh {
                    if let Some(bits) = uc.read_vec(l_addr + (y * row_str) as u64, row_bytes) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = vec![0u8; copy_bytes];
                        for x in 0..lw.min(copy_bytes / 2) {
                            let set = ((bits[x >> 3] >> (7 - (x & 7))) & 1) != 0;
                            let out_p = if set { fg_p } else { bg_p };
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x07, 0x87) => {
                // A2 (continuous bitstream, e.g. sans24/sans28): packed 2-bit MSB-first alpha mask tinted with l_def_color.
                let bit_len = (lw * lh * 2 + 7) / 8;
                if let Some(bits) = uc.read_vec(l_addr, bit_len) {
                    for y in 0..lh {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = uc
                            .read_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let pi = y * lw + x;
                            let shift = (3 - (pi & 3)) * 2;
                            let a = (((bits[pi >> 2] >> shift) & 0x03) as u32) * 85;
                            if a == 0 {
                                continue;
                            }
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(d, sr_def, sg_def, sb_def, a);
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x07, 0x0f) => {
                // A2: packed 2-bit MSB-first alpha mask tinted with l_def_color.
                let row_str = if l_stride == 0 { (lw + 3) / 4 } else { l_stride };
                let row_bytes = (lw + 3) / 4;
                for y in 0..lh {
                    if let Some(src_row) = uc.read_vec(l_addr + (y * row_str) as u64, row_bytes) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = uc
                            .read_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let shift = (3 - (x & 3)) * 2;
                            let a = (((src_row[x >> 2] >> shift) & 0x03) as u32) * 85;
                            if a == 0 {
                                continue;
                            }
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(d, sr_def, sg_def, sb_def, a);
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x07, 0x05 | 0x0d | 0x01) => {
                // A4: packed 4-bit MSB-first alpha mask tinted with l_def_color.
                let row_str = if l_stride == 0 { (lw + 1) / 2 } else { l_stride };
                let row_bytes = (lw + 1) / 2;
                for y in 0..lh {
                    if let Some(src_row) = uc.read_vec(l_addr + (y * row_str) as u64, row_bytes) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = uc
                            .read_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let nib = if (x & 1) == 0 { src_row[x >> 1] >> 4 } else { src_row[x >> 1] & 0x0f };
                            let a = (nib as u32) * 17;
                            if a == 0 {
                                continue;
                            }
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(d, sr_def, sg_def, sb_def, a);
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x07, 0x00 | 0x08) => {
                // A8: 8-bit alpha mask tinted with l_def_color.
                let row_str = if l_stride == 0 { lw } else { l_stride };
                for y in 0..lh {
                    if let Some(src_row) = uc.read_vec(l_addr + (y * row_str) as u64, lw) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = uc
                            .read_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let a = src_row[x] as u32;
                            if a == 0 {
                                continue;
                            }
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(d, sr_def, sg_def, sb_def, a);
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x06, _) => {
                // ARGB8565: RGB565 LE + A8 at [x*3 + 2].
                // When DE_CTL1 bit 0 (scale_en) is set on layer 2, ATS3085S DE scales the source
                // using Q12 registers 0x4006_c600 (src size), 0x4006_c604 (y/x step), 0x4006_c608 (phase).
                let scale_en = layer_idx == 2 && (ctl1 & 1) != 0;
                if scale_en {
                    let src_w = (sc_sz & 0xffff) as usize + 1;
                    let src_h = ((sc_sz >> 16) & 0xffff) as usize + 1;
                    let x_step = (sc_step & 0xffff) as u32;
                    let y_step = ((sc_step >> 16) & 0xffff) as u32;
                    let x_ph0 = (sc_ph & 0xffff) as u32;
                    let y_ph0 = ((sc_ph >> 16) & 0xffff) as u32;
                    let row_str = if l_stride == 0 { src_w * 3 } else { l_stride };
                    if src_w > 0 && src_h > 0 && x_step > 0 && y_step > 0 && row_str * src_h <= 2 * 1024 * 1024 {
                        if let Some(src_buf) = uc.read_vec(l_addr, row_str * src_h) {
                            let sample_px = |sx: usize, sy: usize| -> (u32, u32, u32, u32) {
                                let off = sy * row_str + sx * 3;
                                if off + 3 > src_buf.len() {
                                    return (0, 0, 0, 0);
                                }
                                let p = u16::from_le_bytes([src_buf[off], src_buf[off + 1]]);
                                (
                                    ((p >> 11) & 0x1f) as u32,
                                    ((p >> 5) & 0x3f) as u32,
                                    (p & 0x1f) as u32,
                                    src_buf[off + 2] as u32,
                                )
                            };
                            for y in 0..lh {
                                let sy_q = y_ph0 + (y as u32) * y_step;
                                let sy0 = ((sy_q >> 12) as usize).min(src_h - 1);
                                let sy1 = (sy0 + 1).min(src_h - 1);
                                let fy = sy_q & 0xfff;
                                let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                                let mut dst_row = uc
                                    .read_vec(dst_addr, copy_bytes)
                                    .unwrap_or_else(|| vec![0u8; copy_bytes]);
                                for x in 0..lw.min(copy_bytes / 2) {
                                    let sx_q = x_ph0 + (x as u32) * x_step;
                                    let sx0 = ((sx_q >> 12) as usize).min(src_w - 1);
                                    let sx1 = (sx0 + 1).min(src_w - 1);
                                    let fx = sx_q & 0xfff;
                                    let (r00, g00, b00, a00) = sample_px(sx0, sy0);
                                    let (r10, g10, b10, a10) = sample_px(sx1, sy0);
                                    let (r01, g01, b01, a01) = sample_px(sx0, sy1);
                                    let (r11, g11, b11, a11) = sample_px(sx1, sy1);
                                    let w00 = ((4096 - fx) * (4096 - fy)) as u64;
                                    let w10 = (fx * (4096 - fy)) as u64;
                                    let w01 = ((4096 - fx) * fy) as u64;
                                    let w11 = (fx * fy) as u64;
                                    let a_num = (a00 as u64) * w00
                                        + (a10 as u64) * w10
                                        + (a01 as u64) * w01
                                        + (a11 as u64) * w11;
                                    let a = (a_num >> 24).min(255) as u32;
                                    if a == 0 {
                                        continue;
                                    }
                                    let sr = (((r00 as u64) * (a00 as u64) * w00
                                        + (r10 as u64) * (a10 as u64) * w10
                                        + (r01 as u64) * (a01 as u64) * w01
                                        + (r11 as u64) * (a11 as u64) * w11)
                                        / a_num.max(1))
                                    .min(31) as u32;
                                    let sg = (((g00 as u64) * (a00 as u64) * w00
                                        + (g10 as u64) * (a10 as u64) * w10
                                        + (g01 as u64) * (a01 as u64) * w01
                                        + (g11 as u64) * (a11 as u64) * w11)
                                        / a_num.max(1))
                                    .min(63) as u32;
                                    let sb = (((b00 as u64) * (a00 as u64) * w00
                                        + (b10 as u64) * (a10 as u64) * w10
                                        + (b01 as u64) * (a01 as u64) * w01
                                        + (b11 as u64) * (a11 as u64) * w11)
                                        / a_num.max(1))
                                    .min(31) as u32;
                                    let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                                    let out_p = blend_565(d, sr, sg, sb, a);
                                    dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                                }
                                let _ = uc.write_bytes(dst_addr, &dst_row);
                            }
                            continue;
                        }
                    }
                }
                let row_str = if l_stride == 0 { lw * 3 } else { l_stride };
                for y in 0..lh {
                    if let Some(src_row) = uc.read_vec(l_addr + (y * row_str) as u64, lw * 3) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = uc
                            .read_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|| vec![0u8; copy_bytes]);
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
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x03, _) => {
                // ARGB8888 / BGRA8888: 4 bytes per pixel.
                let row_str = if l_stride == 0 { lw * 4 } else { l_stride };
                for y in 0..lh {
                    if let Some(src_row) = uc.read_vec(l_addr + (y * row_str) as u64, lw * 4) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = uc
                            .read_vec(dst_addr, copy_bytes)
                            .unwrap_or_else(|| vec![0u8; copy_bytes]);
                        for x in 0..lw.min(copy_bytes / 2) {
                            let b = (src_row[x * 4] as u32) >> 3;
                            let g = (src_row[x * 4 + 1] as u32) >> 2;
                            let r = (src_row[x * 4 + 2] as u32) >> 3;
                            let a = src_row[x * 4 + 3] as u32;
                            let d = u16::from_le_bytes([dst_row[x * 2], dst_row[x * 2 + 1]]);
                            let out_p = blend_565(d, r, g, b, a);
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x02, _) => {
                // RGB888 (opaque 24-bit BGR).
                let row_str = if l_stride == 0 { lw * 3 } else { l_stride };
                for y in 0..lh {
                    if let Some(src_row) = uc.read_vec(l_addr + (y * row_str) as u64, lw * 3) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let mut dst_row = vec![0u8; copy_bytes];
                        for x in 0..lw.min(copy_bytes / 2) {
                            let b = (src_row[x * 3] as u16) >> 3;
                            let g = (src_row[x * 3 + 1] as u16) >> 2;
                            let r = (src_row[x * 3 + 2] as u16) >> 3;
                            let out_p = (r << 11) | (g << 5) | b;
                            dst_row[x * 2..x * 2 + 2].copy_from_slice(&out_p.to_le_bytes());
                        }
                        let _ = uc.write_bytes(dst_addr, &dst_row);
                    }
                }
            }
            (0x00, _) => {
                // RGB565 (16 bpp direct copy).
                let row_str = if l_stride == 0 { lw * 2 } else { l_stride };
                for y in 0..lh {
                    if let Some(src_row) = uc.read_vec(l_addr + (y * row_str) as u64, lw * 2) {
                        let dst_addr = wb_addr + ((ly + y) * stride + lx * 2) as u64;
                        let _ = uc.write_bytes(dst_addr, &src_row[..copy_bytes.min(src_row.len())]);
                    }
                }
            }
            _ => {}
        }
    }
}


pub(super) fn composite_view_surfaces_rgba(
    uc: &Unicorn<()>,
    mm: &MmioState,
    width: usize,
    height: usize,
) -> Option<Vec<u8>> {
    if mm.view_surfaces.is_empty() {
        return None;
    }
    let mut visible: Vec<(u8, i32, i32, u64)> = Vec::new();
    let mut entry = [0u8; 0x24];
    for &(surf, data) in &mm.view_surfaces {
        if surf >= 0x40 && uc.mem_read(surf - 0x40, &mut entry).is_ok() {
            let entry_ptr = u32::from_le_bytes([entry[0x14], entry[0x15], entry[0x16], entry[0x17]]);
            if !(0x1000_0000..0x1020_0000).contains(&entry_ptr) {
                continue; // Skip freed/reused view headers whose metadata was overwritten.
            }
            let x1 = i16::from_le_bytes([entry[0x18], entry[0x19]]) as i32;
            let y1 = i16::from_le_bytes([entry[0x1a], entry[0x1b]]) as i32;
            let x2 = i16::from_le_bytes([entry[0x1c], entry[0x1d]]) as i32;
            let y2 = i16::from_le_bytes([entry[0x1e], entry[0x1f]]) as i32;
            let focus = entry[0x22];
            let valid_rect = (x2 - x1 + 1) == width as i32 && (y2 - y1 + 1) == height as i32;
            let intersects = x2 >= 0 && y2 >= 0 && x1 < width as i32 && y1 < height as i32;
            if valid_rect && intersects {
                visible.push((focus, x1, y1, data));
            }
        }
    }
    if visible.is_empty() {
        // When offscreen view_cache neighbors are explicitly parked at +/-width (e.g. view 55 at
        // +466 and view 51 at -466 right after finish_pair()), a remaining tracked surface whose
        // header was cleared during view transition (ep == 0, rect == 0) still holds the real
        // active center buffer (view 59 watchface). Prefer it over the offscreen psram_fb_addr.
        let has_offscreen_neighbors = mm.view_surfaces.iter().any(|&(surf, _)| {
            if surf >= 0x40 && uc.mem_read(surf - 0x40, &mut entry).is_ok() {
                let ep = u32::from_le_bytes([entry[0x14], entry[0x15], entry[0x16], entry[0x17]]);
                let x1 = i16::from_le_bytes([entry[0x18], entry[0x19]]) as i32;
                let x2 = i16::from_le_bytes([entry[0x1c], entry[0x1d]]) as i32;
                (0x1000_0000..0x1020_0000).contains(&ep)
                    && (x2 - x1 + 1) == width as i32
                    && (x2 < 0 || x1 >= width as i32)
            } else {
                false
            }
        });
        if has_offscreen_neighbors {
            for &(surf, data) in &mm.view_surfaces {
                if surf >= 0x40 && uc.mem_read(surf - 0x40, &mut entry).is_ok() {
                    let ep = u32::from_le_bytes([entry[0x14], entry[0x15], entry[0x16], entry[0x17]]);
                    let x1 = i16::from_le_bytes([entry[0x18], entry[0x19]]) as i32;
                    let y1 = i16::from_le_bytes([entry[0x1a], entry[0x1b]]) as i32;
                    let x2 = i16::from_le_bytes([entry[0x1c], entry[0x1d]]) as i32;
                    let y2 = i16::from_le_bytes([entry[0x1e], entry[0x1f]]) as i32;
                    if ep == 0 && x1 == 0 && y1 == 0 && x2 == 0 && y2 == 0 {
                        visible.push((0, 0, 0, data));
                        break;
                    }
                }
            }
        }
        if visible.is_empty() {
            return None;
        }
    }
    visible.sort_by_key(|&(focus, _, _, _)| focus);
    let byte_len = width * height * 2;
    let mut rgb565 = vec![0u8; byte_len];
    let mut any_nz = false;
    for (_, ox, oy, data) in visible {
        if let Ok(src) = uc.mem_read_as_vec(data, byte_len) {
            if !src.iter().any(|&b| b != 0) {
                continue;
            }
            any_nz = true;
            let sy_start = (-oy).max(0) as usize;
            let sy_end = (height as i32 - oy).clamp(0, height as i32) as usize;
            let sx_start = (-ox).max(0) as usize;
            let sx_end = (width as i32 - ox).clamp(0, width as i32) as usize;
            if sx_end <= sx_start || sy_end <= sy_start {
                continue;
            }
            for sy in sy_start..sy_end {
                let dy = (sy as i32 + oy) as usize;
                let dx = (sx_start as i32 + ox) as usize;
                let copy_b = (sx_end - sx_start) * 2;
                let s_off = (sy * width + sx_start) * 2;
                let d_off = (dy * width + dx) * 2;
                rgb565[d_off..d_off + copy_b].copy_from_slice(&src[s_off..s_off + copy_b]);
            }
        }
    }
    any_nz.then(|| decode_rgb565_to_rgba(&rgb565, width, height))
}

pub(super) fn decode_rgb565_to_rgba(raw: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; width * height * 4];
    // Integer circle mask in half-pixel coordinates: (2*x + 1 - w)^2 + (2*y + 1 - h)^2 <= w^2.
    let w2 = width as i32;
    let h2 = height as i32;
    let r_sq = (w2 * w2) as i64;
    for y in 0..height {
        let dy = (2 * y as i32 + 1 - h2) as i64;
        let dy_sq = dy * dy;
        let row_in = y * width * 2;
        let row_out = y * width * 4;
        if dy_sq > r_sq {
            continue;
        }
        let max_dx = ((r_sq - dy_sq) as f64).sqrt() as i32;
        let x0 = ((w2 - max_dx) / 2).max(0) as usize;
        let x1 = ((w2 + max_dx + 1) / 2).min(width as i32) as usize;
        for x in x0..x1 {
            let dx = (2 * x as i32 + 1 - w2) as i64;
            if dx * dx + dy_sq > r_sq {
                continue;
            }
            let s = row_in + x * 2;
            let o = row_out + x * 4;
            let p = u16::from_le_bytes([raw[s], raw[s + 1]]);
            let r5 = ((p >> 11) & 0x1f) as u8;
            let g6 = ((p >> 5) & 0x3f) as u8;
            let b5 = (p & 0x1f) as u8;
            rgba[o] = (r5 << 3) | (r5 >> 2);
            rgba[o + 1] = (g6 << 2) | (g6 >> 4);
            rgba[o + 2] = (b5 << 3) | (b5 >> 2);
            rgba[o + 3] = 255;
        }
    }
    rgba
}

