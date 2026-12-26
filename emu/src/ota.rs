use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;

pub const OTA_OUTER_MAGIC: u32 = 0xdeeb_eefa;
pub const ACTIONS_INNER_MAGIC: u32 = 0xa578_875a;
pub const EXPECTED_DEV_ID: u32 = 4058; // 0x0fda (Zeblaze Btalk 3 GPS / bymm01)
pub const ENTRY0_OFFSET: usize = 0x2c;
pub const ZEPHYR_XIP_FILE_OFFSET: usize = 0x006c;
pub const VECTOR_TABLE_OFFSET: usize = 0x026c;

pub const FLASH_BASE: u64 = 0x1000_0000;
pub const FLASH_END: u64 = 0x1040_0000;
pub const VTOR_ADDR: u64 = FLASH_BASE + 0x0200;
pub const SRAM_BASE: u64 = 0x2ff0_0000;
pub const SRAM_END: u64 = 0x3010_0000;

#[derive(Debug, Clone)]
pub struct VectorTable {
    pub initial_sp: u32,
    pub reset_handler: u32,
    pub nmi: u32,
    pub hard_fault: u32,
    #[allow(dead_code)]
    pub mem_manage: u32,
    #[allow(dead_code)]
    pub bus_fault: u32,
    #[allow(dead_code)]
    pub usage_fault: u32,
    pub svcall: u32,
    #[allow(dead_code)]
    pub debug_mon: u32,
    pub pendsv: u32,
    pub systick: u32,
}

impl VectorTable {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 16 * 4 {
            bail!("vector table truncated ({} bytes)", bytes.len());
        }
        let u32_at = |idx: usize| -> u32 {
            let off = idx * 4;
            u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap())
        };
        Ok(Self {
            initial_sp: u32_at(0),
            reset_handler: u32_at(1),
            nmi: u32_at(2),
            hard_fault: u32_at(3),
            mem_manage: u32_at(4),
            bus_fault: u32_at(5),
            usage_fault: u32_at(6),
            svcall: u32_at(11),
            debug_mon: u32_at(12),
            pendsv: u32_at(14),
            systick: u32_at(15),
        })
    }

    pub fn validate(&self) -> Vec<(&'static str, bool, String)> {
        let mut checks = Vec::new();
        let sp = self.initial_sp as u64;
        checks.push((
            "Initial SP in SRAM",
            (SRAM_BASE..SRAM_END).contains(&sp),
            format!("0x{:08x} (expected 0x{:08x}..0x{:08x})", self.initial_sp, SRAM_BASE, SRAM_END),
        ));

        for (name, addr) in [
            ("Reset", self.reset_handler),
            ("NMI", self.nmi),
            ("HardFault", self.hard_fault),
            ("SVCall", self.svcall),
            ("PendSV", self.pendsv),
            ("SysTick", self.systick),
        ] {
            let thumb_ok = (addr & 1) == 1;
            let addr64 = (addr & !1) as u64;
            let range_ok = (FLASH_BASE..FLASH_END).contains(&addr64);
            checks.push((
                name,
                thumb_ok && range_ok,
                format!("0x{:08x} (thumb={}, in_flash={})", addr, thumb_ok, range_ok),
            ));
        }
        checks
    }
}

#[derive(Debug, Clone)]
pub struct OtaImage {
    pub raw: Vec<u8>,
    pub magic: u32,
    pub header_crc: u32,
    pub computed_crc: u32,
    #[allow(dead_code)]
    pub total_size_field: u32,
    #[allow(dead_code)]
    pub file_count: u32,
    pub dev_id: u32,
    pub entry0_name: String,
    pub entry0_offset: u32,
    pub entry0_size: u32,
    pub inner_magic: u32,
    pub vectors: VectorTable,
}

impl OtaImage {
    pub fn from_file(path: &Path) -> Result<Self> {
        let raw = fs::read(path)
            .with_context(|| format!("failed to read OTA image at {}", path.display()))?;
        Self::parse(raw)
    }

    pub fn parse(raw: Vec<u8>) -> Result<Self> {
        if raw.len() < VECTOR_TABLE_OFFSET + 64 {
            bail!(
                "OTA file too small ({} bytes, need at least {})",
                raw.len(),
                VECTOR_TABLE_OFFSET + 64
            );
        }
        let u32_at = |off: usize| -> u32 {
            u32::from_le_bytes(raw[off..off + 4].try_into().unwrap())
        };

        let magic = u32_at(0x00);
        let header_crc = u32_at(0x04);
        let computed_crc = crc32fast::hash(&raw[ENTRY0_OFFSET..]);
        let total_size_field = u32_at(0x08);
        let file_count = u32_at(0x0c);
        let dev_id = u32_at(0x10);
        let name_end = raw[0x14..0x24]
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(16);
        let entry0_name = String::from_utf8_lossy(&raw[0x14..0x14 + name_end]).to_string();
        let entry0_offset = u32_at(0x24);
        let entry0_size = u32_at(0x28);
        let inner_magic = u32_at(ENTRY0_OFFSET);
        let vectors = VectorTable::parse(&raw[VECTOR_TABLE_OFFSET..])?;

        Ok(Self {
            raw,
            magic,
            header_crc,
            computed_crc,
            total_size_field,
            file_count,
            dev_id,
            entry0_name,
            entry0_offset,
            entry0_size,
            inner_magic,
            vectors,
        })
    }

    pub fn zephyr_xip_bytes(&self) -> &[u8] {
        &self.raw[ZEPHYR_XIP_FILE_OFFSET..]
    }

    /// Packs a raw Actions XIP image (vector table at `+0x0200`) into a valid `.ota` container
    /// with outer magic `0xdeeb_eefa`, inner Actions magic `0xa578_875a`, and IEEE CRC-32.
    pub fn pack_xip(xip: &[u8], entry_name: &str, dev_id: u32) -> Result<Vec<u8>> {
        if xip.len() < 0x240 {
            bail!(
                "XIP binary too small ({} bytes, need at least 0x240 with vector table at +0x200)",
                xip.len()
            );
        }
        let inner_len = 0x40 + xip.len(); // 0x2c..0x6c inner header + XIP payload
        let total_len = ENTRY0_OFFSET + inner_len;
        let mut raw = vec![0u8; total_len];
        raw[0x00..0x04].copy_from_slice(&OTA_OUTER_MAGIC.to_le_bytes());
        raw[0x08..0x0c].copy_from_slice(&(total_len as u32).to_le_bytes());
        raw[0x0c..0x10].copy_from_slice(&1u32.to_le_bytes()); // file_count
        raw[0x10..0x14].copy_from_slice(&dev_id.to_le_bytes());
        let name_b = entry_name.as_bytes();
        let copy_n = name_b.len().min(15);
        raw[0x14..0x14 + copy_n].copy_from_slice(&name_b[..copy_n]);
        raw[0x24..0x28].copy_from_slice(&(ENTRY0_OFFSET as u32).to_le_bytes());
        raw[0x28..0x2c].copy_from_slice(&(inner_len as u32).to_le_bytes());
        raw[ENTRY0_OFFSET..ENTRY0_OFFSET + 4].copy_from_slice(&ACTIONS_INNER_MAGIC.to_le_bytes());
        raw[ZEPHYR_XIP_FILE_OFFSET..].copy_from_slice(xip);
        let crc = crc32fast::hash(&raw[ENTRY0_OFFSET..]);
        raw[0x04..0x08].copy_from_slice(&crc.to_le_bytes());
        Ok(raw)
    }

    pub fn verify(&self) -> (bool, Vec<(&'static str, bool, String)>) {
        let mut checks = vec![
            (
                "Outer OTA magic",
                self.magic == OTA_OUTER_MAGIC,
                format!("0x{:08x} (expected 0x{:08x})", self.magic, OTA_OUTER_MAGIC),
            ),
            (
                "Outer IEEE CRC-32",
                self.header_crc == self.computed_crc,
                format!("header=0x{:08x}, computed=0x{:08x}", self.header_crc, self.computed_crc),
            ),
            (
                "Device ID (hw)",
                self.dev_id == EXPECTED_DEV_ID,
                format!("{} (0x{:04x}, expected {} / 0x{:04x})", self.dev_id, self.dev_id, EXPECTED_DEV_ID, EXPECTED_DEV_ID),
            ),
            (
                "Inner Actions magic",
                self.inner_magic == ACTIONS_INNER_MAGIC,
                format!("0x{:08x} (expected 0x{:08x})", self.inner_magic, ACTIONS_INNER_MAGIC),
            ),
            (
                "Entry 0 offset",
                self.entry0_offset as usize == ENTRY0_OFFSET,
                format!("0x{:x} (name={}, size={} B)", self.entry0_offset, self.entry0_name, self.entry0_size),
            ),
        ];
        checks.extend(self.vectors.validate());
        let all_ok = checks.iter().all(|(_, ok, _)| *ok);
        (all_ok, checks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_xip_round_trips_and_passes_verify() {
        let mut xip = vec![0xffu8; 0x1000];
        let vt = 0x200usize;
        xip[vt..vt + 4].copy_from_slice(&0x2ff8_0000u32.to_le_bytes()); // SP
        xip[vt + 4..vt + 8].copy_from_slice(&0x1000_0401u32.to_le_bytes()); // Reset
        xip[vt + 8..vt + 12].copy_from_slice(&0x1000_0421u32.to_le_bytes()); // NMI
        xip[vt + 12..vt + 16].copy_from_slice(&0x1000_0421u32.to_le_bytes()); // HardFault
        xip[vt + 44..vt + 48].copy_from_slice(&0x1000_0421u32.to_le_bytes()); // SVCall
        xip[vt + 56..vt + 60].copy_from_slice(&0x1000_0421u32.to_le_bytes()); // PendSV
        xip[vt + 60..vt + 64].copy_from_slice(&0x1000_0421u32.to_le_bytes()); // SysTick

        let ota_bytes = OtaImage::pack_xip(&xip, "custom_os.bin", EXPECTED_DEV_ID).expect("pack");
        let parsed = OtaImage::parse(ota_bytes).expect("parse");
        let (ok, checks) = parsed.verify();
        assert!(ok, "packed OTA failed verify: {checks:?}");
        assert_eq!(parsed.entry0_name, "custom_os.bin");
        assert_eq!(parsed.zephyr_xip_bytes(), xip.as_slice());
    }
}
