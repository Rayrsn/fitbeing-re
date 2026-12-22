/// Decompresses a raw LZ4 block into at most `dst_cap` bytes.
pub(super) fn lz4_decompress_block(src: &[u8], dst_cap: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(dst_cap);
    let mut i = 0usize;
    while i < src.len() {
        let tok = src[i];
        i += 1;

        let mut lit_len = (tok >> 4) as usize;
        if lit_len == 15 {
            while i < src.len() {
                let b = src[i];
                i += 1;
                lit_len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        if i + lit_len > src.len() {
            return None;
        }
        let copy_lit = lit_len.min(dst_cap.saturating_sub(out.len()));
        out.extend_from_slice(&src[i..i + copy_lit]);
        i += lit_len;
        if out.len() >= dst_cap || i >= src.len() {
            break;
        }

        if i + 2 > src.len() {
            return None;
        }
        let off = (src[i] as usize) | ((src[i + 1] as usize) << 8);
        i += 2;
        if off == 0 || off > out.len() {
            return None;
        }

        let mut match_len = (tok & 0x0f) as usize + 4;
        if match_len == 19 {
            while i < src.len() {
                let b = src[i];
                i += 1;
                match_len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        for _ in 0..match_len {
            if out.len() >= dst_cap {
                break;
            }
            let b = out[out.len() - off];
            out.push(b);
        }
    }
    Some(out)
}

