//! Minimal GDB Remote Serial Protocol (RSP) framing & ARM Cortex-M4F command codec.
//!
//! Pure, tested protocol layer supporting `qSupported`, `?`, `g`, `m`, `M`, `Z0`, `z0`, `c`, `s`
//! so `target remote :1234` can attach to any emulated stock or custom OS image.

#![allow(dead_code)]

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::TcpListener;

/// Computes the 8-bit modulo-256 RSP checksum of `payload`.
pub fn rsp_checksum(payload: &str) -> u8 {
    payload.bytes().fold(0u8, |acc, b| acc.wrapping_add(b))
}

/// Frames a payload as `$<payload>#<xx>`.
pub fn frame_packet(payload: &str) -> String {
    let cs = rsp_checksum(payload);
    format!("${payload}#{cs:02x}")
}

/// Parses a single `$<payload>#<xx>` packet from `buf`, verifying its checksum.
/// Returns `Ok(Some((payload, consumed_bytes)))` when a valid packet is present.
pub fn parse_packet(buf: &str) -> Result<Option<(String, usize)>, &'static str> {
    let Some(start) = buf.find('$') else {
        return Ok(None);
    };
    let rest = &buf[start + 1..];
    let Some(hash_rel) = rest.find('#') else {
        return Ok(None);
    };
    if rest.len() < hash_rel + 3 {
        return Ok(None);
    }
    let payload = &rest[..hash_rel];
    let cs_hex = &rest[hash_rel + 1..hash_rel + 3];
    let expected = u8::from_str_radix(cs_hex, 16).map_err(|_| "invalid RSP checksum hex")?;
    let actual = rsp_checksum(payload);
    if expected != actual {
        return Err("RSP checksum mismatch");
    }
    Ok(Some((payload.to_string(), start + 1 + hash_rel + 3)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GdbAction {
    Reply(String),
    Continue,
    Step,
}

/// Minimal stateless ARMv7-M RSP target state.
#[derive(Debug, Default)]
pub struct GdbTarget {
    pub breakpoints: BTreeSet<u32>,
}

impl GdbTarget {
    pub fn handle_packet(
        &mut self,
        pkt: &str,
        regs: &[u32; 16],
        xpsr: u32,
        read_mem: impl Fn(u32, usize) -> Option<Vec<u8>>,
        mut write_mem: impl FnMut(u32, &[u8]) -> bool,
    ) -> GdbAction {
        if pkt.starts_with("qSupported") {
            return GdbAction::Reply("PacketSize=4000;swbreak+;hwbreak+".into());
        }
        if pkt == "?" {
            return GdbAction::Reply("S05".into()); // SIGTRAP
        }
        if pkt == "g" {
            // 16 GPRs + xPSR (little-endian hex)
            let mut out = String::with_capacity(17 * 8);
            for &r in regs {
                for b in r.to_le_bytes() {
                    out.push_str(&format!("{b:02x}"));
                }
            }
            for b in xpsr.to_le_bytes() {
                out.push_str(&format!("{b:02x}"));
            }
            return GdbAction::Reply(out);
        }
        if let Some(rest) = pkt.strip_prefix('m') {
            if let Some((a_s, l_s)) = rest.split_once(',') {
                if let (Ok(addr), Ok(len)) = (u32::from_str_radix(a_s, 16), usize::from_str_radix(l_s, 16)) {
                    if let Some(bytes) = read_mem(addr, len.min(0x4000)) {
                        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                        return GdbAction::Reply(hex);
                    }
                    return GdbAction::Reply("E01".into());
                }
            }
            return GdbAction::Reply("E01".into());
        }
        if let Some(rest) = pkt.strip_prefix('M') {
            if let Some((hdr, hex)) = rest.split_once(':') {
                if let Some((a_s, _l_s)) = hdr.split_once(',') {
                    if let Ok(addr) = u32::from_str_radix(a_s, 16) {
                        let mut bytes = Vec::with_capacity(hex.len() / 2);
                        let b = hex.as_bytes();
                        for chunk in b.chunks_exact(2) {
                            let s = std::str::from_utf8(chunk).unwrap_or("00");
                            bytes.push(u8::from_str_radix(s, 16).unwrap_or(0));
                        }
                        return if write_mem(addr, &bytes) {
                            GdbAction::Reply("OK".into())
                        } else {
                            GdbAction::Reply("E01".into())
                        };
                    }
                }
            }
            return GdbAction::Reply("E01".into());
        }
        if let Some(rest) = pkt.strip_prefix("Z0,").or_else(|| pkt.strip_prefix("Z1,")) {
            if let Some((a_s, _)) = rest.split_once(',') {
                if let Ok(addr) = u32::from_str_radix(a_s, 16) {
                    self.breakpoints.insert(addr & !1);
                    return GdbAction::Reply("OK".into());
                }
            }
            return GdbAction::Reply("E01".into());
        }
        if let Some(rest) = pkt.strip_prefix("z0,").or_else(|| pkt.strip_prefix("z1,")) {
            if let Some((a_s, _)) = rest.split_once(',') {
                if let Ok(addr) = u32::from_str_radix(a_s, 16) {
                    self.breakpoints.remove(&(addr & !1));
                    return GdbAction::Reply("OK".into());
                }
            }
            return GdbAction::Reply("E01".into());
        }
        if pkt == "c" || pkt.starts_with('c') {
            return GdbAction::Continue;
        }
        if pkt == "s" || pkt.starts_with('s') {
            return GdbAction::Step;
        }
        if pkt == "Hg0" || pkt == "Hc0" || pkt == "Hc-1" {
            return GdbAction::Reply("OK".into());
        }
        GdbAction::Reply(String::new())
    }

    /// Runs a single RSP command loop over a TCP/byte stream until the client disconnects,
    /// `Continue`, or `Step` is requested.
    pub fn serve_stream<S: Read + Write>(
        &mut self,
        stream: &mut S,
        regs: &[u32; 16],
        xpsr: u32,
        read_mem: impl Fn(u32, usize) -> Option<Vec<u8>>,
        mut write_mem: impl FnMut(u32, &[u8]) -> bool,
    ) -> std::io::Result<Option<GdbAction>> {
        let mut buf = String::new();
        let mut tmp = [0u8; 512];
        loop {
            let n = stream.read(&mut tmp)?;
            if n == 0 {
                return Ok(None);
            }
            buf.push_str(&String::from_utf8_lossy(&tmp[..n]));
            while let Some(res) = parse_packet(&buf).transpose() {
                match res {
                    Ok((pkt, consumed)) => {
                        buf.drain(..consumed);
                        stream.write_all(b"+")?;
                        match self.handle_packet(&pkt, regs, xpsr, &read_mem, &mut write_mem) {
                            GdbAction::Reply(r) => {
                                stream.write_all(frame_packet(&r).as_bytes())?;
                                stream.flush()?;
                            }
                            act @ (GdbAction::Continue | GdbAction::Step) => {
                                stream.flush()?;
                                return Ok(Some(act));
                            }
                        }
                    }
                    Err(_) => {
                        buf.clear();
                        stream.write_all(b"-")?;
                        stream.flush()?;
                        break;
                    }
                }
            }
        }
    }

    /// Binds `127.0.0.1:<port>` and accepts one GDB client connection.
    pub fn accept_local(port: u16) -> std::io::Result<std::net::TcpStream> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let (stream, _) = listener.accept()?;
        Ok(stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rsp_framing_and_checksum_round_trip() {
        let wire = frame_packet("S05");
        assert_eq!(wire, "$S05#b8");
        let parsed = parse_packet(&format!("+{wire}")).unwrap().unwrap();
        assert_eq!(parsed.0, "S05");
        assert_eq!(parsed.1, wire.len() + 1);
        assert!(parse_packet("$S05#00").is_err());
        assert_eq!(parse_packet("$S05#b").unwrap(), None);
    }

    #[test]
    fn gdb_target_handles_regs_mem_and_breakpoints() {
        let mut target = GdbTarget::default();
        let mut regs = [0u32; 16];
        regs[0] = 0x1122_3344;
        regs[15] = 0x1000_0400;
        let mut mem = vec![0xaa, 0xbb, 0xcc, 0xdd];

        assert_eq!(
            target.handle_packet("?", &regs, 0x0100_0000, |_, _| None, |_, _| false),
            GdbAction::Reply("S05".into())
        );
        let GdbAction::Reply(g_hex) =
            target.handle_packet("g", &regs, 0x0100_0000, |_, _| None, |_, _| false)
        else {
            panic!("expected reply");
        };
        assert_eq!(g_hex.len(), 17 * 8);
        assert!(g_hex.starts_with("44332211"));
        assert!(g_hex.ends_with("00000001"));

        assert_eq!(
            target.handle_packet(
                "m2ff00000,4",
                &regs,
                0x0100_0000,
                |_, n| Some(mem[..n].to_vec()),
                |_, _| false
            ),
            GdbAction::Reply("aabbccdd".into())
        );
        assert_eq!(
            target.handle_packet(
                "M2ff00000,2:dead",
                &regs,
                0x0100_0000,
                |_, _| None,
                |_, b| {
                    mem[..b.len()].copy_from_slice(b);
                    true
                }
            ),
            GdbAction::Reply("OK".into())
        );
        assert_eq!(&mem, &[0xde, 0xad, 0xcc, 0xdd]);
        assert_eq!(
            target.handle_packet("Z0,10000401,2", &regs, 0, |_, _| None, |_, _| false),
            GdbAction::Reply("OK".into())
        );
        assert!(target.breakpoints.contains(&0x1000_0400));
        assert_eq!(
            target.handle_packet("z0,10000400,2", &regs, 0, |_, _| None, |_, _| false),
            GdbAction::Reply("OK".into())
        );
        assert!(target.breakpoints.is_empty());
        assert_eq!(
            target.handle_packet("c", &regs, 0, |_, _| None, |_, _| false),
            GdbAction::Continue
        );
        assert_eq!(
            target.handle_packet("s", &regs, 0, |_, _| None, |_, _| false),
            GdbAction::Step
        );
    }

    #[test]
    fn gdb_serve_stream_speaks_rsp_over_tcp_loopback() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap();
        let client_handle = std::thread::spawn(move || {
            let mut c = std::net::TcpStream::connect(addr).expect("connect");
            let q = format!("{}{}", frame_packet("?"), frame_packet("c"));
            c.write_all(q.as_bytes()).unwrap();
            let mut resp = Vec::new();
            let mut buf = [0u8; 64];
            while resp.len() < 9 {
                let n = c.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                resp.extend_from_slice(&buf[..n]);
            }
            String::from_utf8(resp).unwrap()
        });
        let (mut srv, _) = listener.accept().expect("accept");
        let mut target = GdbTarget::default();
        let regs = [0u32; 16];
        let act = target
            .serve_stream(&mut srv, &regs, 0x0100_0000, |_, _| None, |_, _| false)
            .expect("serve");
        assert_eq!(act, Some(GdbAction::Continue));
        let wire = client_handle.join().unwrap();
        assert!(wire.starts_with("+$S05#b8+"), "unexpected RSP wire: {wire:?}");
    }
}
