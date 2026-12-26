//! Virtual Creek wearable BLE protocol framing & local bridge codec.
//!
//! Implements the verified Btalk 3 GPS wire format documented in `notes/wire_protocol.md`:
//! - Single / first packet: `ctrl=0xC1, seq, dir, version=0x01, cmd_id: u16 BE, total_len: u16 LE, rsv[3], payload`
//! - Continuation packets: `ctrl=0xC2` (middle) / `0xC3` (final) + `seq`
//! - Trailing CRC-16/CCITT-FALSE (LE) on RX frames (`poly=0x1021, init=0xFFFF`).

#![allow(dead_code)]

pub const CTRL_FIRST: u8 = 0xc1;
pub const CTRL_MID: u8 = 0xc2;
pub const CTRL_FINAL: u8 = 0xc3;
pub const HEADER_LEN: usize = 11;
pub const MAX_ATT_PAYLOAD: usize = 244;

/// CRC-16/CCITT-FALSE (`poly=0x1021, init=0xFFFF, refin=false, refout=false, xorout=0x0000`).
pub fn crc16_ccitt_false(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xffff;
    for &b in bytes {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreekFrame {
    pub seq: u8,
    pub dir: u8,
    pub version: u8,
    pub cmd_id: u16,
    pub status: u8,
    pub payload: Vec<u8>,
}

/// Encodes a watch→phone RX frame with CRC-16/CCITT-FALSE trailer, splitting into
/// `0xC1` / `0xC2` / `0xC3` ATT fragments when exceeding `mtu`.
pub fn encode_rx_fragments(
    seq: u8,
    cmd_id: u16,
    status: u8,
    payload: &[u8],
    mtu: usize,
) -> Vec<Vec<u8>> {
    let total_len = HEADER_LEN + payload.len();
    let mut raw = Vec::with_capacity(total_len + 2);
    raw.push(CTRL_FIRST);
    raw.push(seq);
    raw.push(0x00); // RX reply/event
    raw.push(0x01); // version
    raw.extend_from_slice(&cmd_id.to_be_bytes());
    raw.extend_from_slice(&(total_len as u16).to_le_bytes());
    raw.extend_from_slice(&[0x00, 0x00, status]);
    raw.extend_from_slice(payload);
    let crc = crc16_ccitt_false(&raw);
    raw.extend_from_slice(&crc.to_le_bytes());

    let max_chunk = mtu.max(HEADER_LEN + 2);
    if raw.len() <= max_chunk {
        return vec![raw];
    }
    let mut frags = Vec::new();
    frags.push(raw[..max_chunk].to_vec());
    let mut off = max_chunk;
    let body_cap = (max_chunk - 2).max(1);
    while off < raw.len() {
        let end = (off + body_cap).min(raw.len());
        let ctrl = if end == raw.len() { CTRL_FINAL } else { CTRL_MID };
        let mut chunk = Vec::with_capacity(2 + (end - off));
        chunk.push(ctrl);
        chunk.push(seq);
        chunk.extend_from_slice(&raw[off..end]);
        frags.push(chunk);
        off = end;
    }
    frags
}

/// Reassembles a single `0xC1` (+ optional `0xC2`/`0xC3`) frame into a `CreekFrame`.
pub fn decode_frame(fragments: &[Vec<u8>]) -> Result<CreekFrame, &'static str> {
    let first = fragments.first().ok_or("empty fragment list")?;
    if first.len() < HEADER_LEN || first[0] != CTRL_FIRST {
        return Err("invalid first fragment header");
    }
    let seq = first[1];
    let mut full = first.clone();
    for frag in &fragments[1..] {
        if frag.len() < 2 || frag[1] != seq || (frag[0] != CTRL_MID && frag[0] != CTRL_FINAL) {
            return Err("invalid continuation fragment");
        }
        full.extend_from_slice(&frag[2..]);
    }
    let total_len = u16::from_le_bytes([full[6], full[7]]) as usize;
    if total_len < HEADER_LEN || total_len > full.len() {
        return Err("truncated Creek payload");
    }
    if full.len() == total_len + 2 {
        let expected = u16::from_le_bytes([full[total_len], full[total_len + 1]]);
        let actual = crc16_ccitt_false(&full[..total_len]);
        // TX empty-payload inquiries may carry 0x0000 CRC placeholder.
        if !(expected == 0 && total_len == HEADER_LEN) && expected != actual {
            return Err("CRC-16 mismatch");
        }
    }
    Ok(CreekFrame {
        seq,
        dir: full[2],
        version: full[3],
        cmd_id: u16::from_be_bytes([full[4], full[5]]),
        status: full[10],
        payload: full[HEADER_LEN..total_len].to_vec(),
    })
}

/// Generates a minimal virtual watch reply for core handshake commands (`0x0022` MTU,
/// `0x0001` device info ping), returning `status=1` (unsupported) for unimplemented commands.
pub fn handle_virtual_ble_cmd(req: &CreekFrame) -> Vec<Vec<u8>> {
    let rx_seq = req.seq | 0x80;
    match req.cmd_id {
        // 0x0022 MTU negotiation reply: {1: 1, 2: 244}
        0x0022 => encode_rx_fragments(rx_seq, 0x0022, 0, &[0x08, 0x01, 0x10, 0xf4, 0x01], MAX_ATT_PAYLOAD),
        // 0x0001 device_info stub: {1: 4058 (varint)}
        0x0001 => encode_rx_fragments(rx_seq, 0x0001, 0, &[0x08, 0xda, 0x1f], MAX_ATT_PAYLOAD),
        // 0x0002 time sync ACK
        0x0002 => encode_rx_fragments(rx_seq, 0x0002, 0, &[], MAX_ATT_PAYLOAD),
        // Unsupported command: rsv[2] = 1
        cmd => encode_rx_fragments(rx_seq, cmd, 1, &[], MAX_ATT_PAYLOAD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creek_frame_encode_fragment_and_crc_round_trip() {
        let payload: Vec<u8> = (0..300).map(|i| (i & 0xff) as u8).collect();
        let frags = encode_rx_fragments(0x85, 0x0016, 0, &payload, MAX_ATT_PAYLOAD);
        assert_eq!(frags.len(), 2);
        assert_eq!(frags[0][0], CTRL_FIRST);
        assert_eq!(frags[1][0], CTRL_FINAL);
        let decoded = decode_frame(&frags).expect("decode fragmented frame");
        assert_eq!(decoded.seq, 0x85);
        assert_eq!(decoded.cmd_id, 0x0016);
        assert_eq!(decoded.status, 0);
        assert_eq!(decoded.payload, payload);

        let mut bad = frags.clone();
        bad[0][11] ^= 0xff;
        assert!(decode_frame(&bad).is_err());
    }

    #[test]
    fn virtual_ble_replies_to_mtu_and_device_info() {
        let mtu_req = CreekFrame {
            seq: 0x03,
            dir: 1,
            version: 1,
            cmd_id: 0x0022,
            status: 0,
            payload: vec![],
        };
        let reply = decode_frame(&handle_virtual_ble_cmd(&mtu_req)).unwrap();
        assert_eq!(reply.seq, 0x83);
        assert_eq!(reply.cmd_id, 0x0022);
        assert_eq!(reply.status, 0);
        assert_eq!(reply.payload, vec![0x08, 0x01, 0x10, 0xf4, 0x01]);

        let unkn_req = CreekFrame {
            cmd_id: 0x0030,
            ..mtu_req
        };
        let unkn = decode_frame(&handle_virtual_ble_cmd(&unkn_req)).unwrap();
        assert_eq!(unkn.status, 1);
    }
}
