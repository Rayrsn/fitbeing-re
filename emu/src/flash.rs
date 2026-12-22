use crate::ota::OtaImage;
use std::fs;
use std::path::{Path, PathBuf};

pub const NOR_FLASH_SIZE: usize = 16 * 1024 * 1024; // 16 MiB (128 Mbit) SPI NOR
pub const NOR_FW0_SYS_OFFSET: u32 = 0x0002_4000;
pub const NOR_FW0_PARA_OFFSET: u32 = 0x0000_1000;

/// Real 16 MiB SPI NOR image assembled from dumped `captures/part_*.bin` partitions.
pub struct NorFlashImage {
    pub data: Vec<u8>,
    pub loaded_parts: Vec<(&'static str, u32, usize)>,
}

impl NorFlashImage {
    /// Load all available dumped partitions from `captures_dir` into a 16 MiB erased buffer.
    /// Returns `None` if `part_2_fw0_para.bin` is not present.
    pub fn from_captures_dir(captures_dir: &Path, ota: &OtaImage) -> Option<Self> {
        let layout: [(&'static str, u32, &'static str); 12] = [
            ("fw0_para", NOR_FW0_PARA_OFFSET, "part_2_fw0_para.bin"),
            ("fw0_rec", 0x0000_4000, "part_3_fw0_rec.bin"),
            ("fw0_sdfs", 0x0023_4000, "part_5_fw0_sdfs.bin"),
            ("nvram_fa1", 0x0023_e000, "part_6_nvram_fa1.bin"),
            ("nvram_fa2", 0x0023_f000, "part_7_nvram_fa2.bin"),
            ("nvram_us", 0x0024_1000, "part_8_nvram_us.bin"),
            ("sdfs_k", 0x0024_3000, "part_20_sdfs_k.bin"),
            ("res_a", 0x002c_3000, "part_10_res_a.bin"),
            ("res_ext", 0x0055_0000, "part_11_res_ext.bin"),
            ("font", 0x0058_0000, "part_12_font.bin"),
            ("udisk", 0x0084_0000, "part_40_udisk.bin"),
            ("user", 0x00b4_0000, "part_42_user.bin"),
        ];

        if !captures_dir.join("part_2_fw0_para.bin").is_file() {
            return None;
        }

        let mut data = vec![0xffu8; NOR_FLASH_SIZE];
        let mut loaded_parts = Vec::new();
        for (name, off, filename) in layout {
            let path = captures_dir.join(filename);
            if let Ok(bytes) = fs::read(&path) {
                let start = off as usize;
                let end = (start + bytes.len()).min(NOR_FLASH_SIZE);
                if end > start {
                    let len = end - start;
                    data[start..end].copy_from_slice(&bytes[..len]);
                    loaded_parts.push((name, off, len));
                }
            }
        }

        // Overlay active fw0_sys with the OTA image being emulated so stock & patched OTAs stay coherent.
        let xip = ota.zephyr_xip_bytes();
        let fw_start = NOR_FW0_SYS_OFFSET as usize;
        let fw_len = xip.len().min(0x0021_0000);
        if fw_start + fw_len <= NOR_FLASH_SIZE {
            data[fw_start..fw_start + fw_len].copy_from_slice(&xip[..fw_len]);
            loaded_parts.push(("fw0_sys", NOR_FW0_SYS_OFFSET, fw_len));
        }

        Some(Self { data, loaded_parts })
    }

    /// Searches common repo-relative paths for dumped `captures/part_*.bin` files.
    pub fn load_default(ota: &OtaImage) -> Option<Self> {
        let candidates = [
            PathBuf::from("captures"),
            PathBuf::from("../captures"),
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures")),
        ];
        for dir in candidates {
            if let Some(img) = Self::from_captures_dir(&dir, ota) {
                return Some(img);
            }
        }
        None
    }

    /// Returns the 0x300-byte ACPT partition table from `fw0_para` (`0x0000_1000`).
    pub fn part_table_bytes(&self) -> &[u8] {
        let start = NOR_FW0_PARA_OFFSET as usize;
        &self.data[start..start + 0x300]
    }

    pub fn read(&self, addr: u32, len: usize) -> Vec<u8> {
        let mut out = vec![0xffu8; len];
        let start = addr as usize;
        if start < self.data.len() {
            let copy_len = len.min(self.data.len() - start);
            out[..copy_len].copy_from_slice(&self.data[start..start + copy_len]);
        }
        out
    }

    pub fn write(&mut self, addr: u32, bytes: &[u8]) {
        let start = addr as usize;
        if start < self.data.len() {
            let copy_len = bytes.len().min(self.data.len() - start);
            self.data[start..start + copy_len].copy_from_slice(&bytes[..copy_len]);
        }
    }

    pub fn erase(&mut self, addr: u32, len: usize) {
        let start = addr as usize;
        if start < self.data.len() {
            let end = (start + len).min(self.data.len());
            self.data[start..end].fill(0xff);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

#[derive(Debug, Clone)]
pub struct Partition {
    pub name: &'static str,
    pub offset: u32,
    pub size: u32,
    pub mirror_id: u8,
    pub data_len: usize,
    pub crc32: u32,
}

#[derive(Debug, Clone)]
pub struct VirtualFlash {
    pub active_slot: Slot,
    pub partitions: Vec<Partition>,
}

impl VirtualFlash {
    /// Models the real ATS3085S NOR partition layout referenced in `os_ota.c`.
    pub fn default_btalk3_gps() -> Self {
        Self {
            active_slot: Slot::A,
            partitions: vec![
                Partition { name: "mbrec",      offset: 0x0000_0000, size: 0x0000_4000, mirror_id: 0, data_len: 0, crc32: 0 },
                Partition { name: "bootloader", offset: 0x0000_4000, size: 0x0001_0000, mirror_id: 0, data_len: 0, crc32: 0 },
                Partition { name: "recovery",   offset: 0x0001_4000, size: 0x0004_0000, mirror_id: 0, data_len: 0, crc32: 0 },
                Partition { name: "firmware_a", offset: 0x0005_4000, size: 0x0024_0000, mirror_id: 1, data_len: 0, crc32: 0 },
                Partition { name: "firmware_b", offset: 0x0029_4000, size: 0x0024_0000, mirror_id: 2, data_len: 0, crc32: 0 },
                Partition { name: "dial_local", offset: 0x004d_4000, size: 0x0030_0000, mirror_id: 0, data_len: 0, crc32: 0 },
                Partition { name: "usrdata",    offset: 0x007d_4000, size: 0x0008_0000, mirror_id: 0, data_len: 0, crc32: 0 },
            ],
        }
    }

    /// Simulates Actions `os_ota.c` staging into the inactive A/B firmware slot.
    /// Rolls back (leaves `active_slot` untouched) if any container/vector check fails
    /// or if the image exceeds the target partition size.
    pub fn stage_ota(&mut self, ota: &OtaImage) -> Result<Slot, String> {
        let (ok, checks) = ota.verify();
        if !ok {
            let failed: Vec<String> = checks
                .into_iter()
                .filter(|(_, passed, _)| !passed)
                .map(|(name, _, detail)| format!("{name}: {detail}"))
                .collect();
            return Err(format!(
                "OTA rejected (rolled back to {:?}): {}",
                self.active_slot,
                failed.join("; ")
            ));
        }

        let target_slot = match self.active_slot {
            Slot::A => Slot::B,
            Slot::B => Slot::A,
        };
        let target_name = match target_slot {
            Slot::A => "firmware_a",
            Slot::B => "firmware_b",
        };
        let xip = ota.zephyr_xip_bytes();
        let part = self
            .partitions
            .iter_mut()
            .find(|p| p.name == target_name)
            .expect("firmware slot must exist");

        if xip.len() > part.size as usize {
            return Err(format!(
                "OTA too large for {target_name}: {} bytes > {} bytes (rolled back to {:?})",
                xip.len(),
                part.size,
                self.active_slot
            ));
        }

        part.data_len = xip.len();
        part.crc32 = crc32fast::hash(xip);
        self.active_slot = target_slot;
        Ok(target_slot)
    }
}
