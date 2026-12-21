use crate::ota::OtaImage;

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
