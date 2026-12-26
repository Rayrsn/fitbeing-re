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
        let layout: [(&'static str, u32, &'static str); 13] = [
            ("fw0_boot", 0x0000_0000, "part_1_fw0_boot.bin"),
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

    /// NOR-accurate write: bits can only transition `1 -> 0` (must `erase` to restore `1`s).
    pub fn program_nor(&mut self, addr: u32, bytes: &[u8]) {
        let start = addr as usize;
        if start < self.data.len() {
            let copy_len = bytes.len().min(self.data.len() - start);
            for (dst, &src) in self.data[start..start + copy_len].iter_mut().zip(&bytes[..copy_len]) {
                *dst &= src;
            }
        }
    }

    pub fn erase(&mut self, addr: u32, len: usize) {
        let start = addr as usize;
        if start < self.data.len() {
            let end = (start + len).min(self.data.len());
            self.data[start..end].fill(0xff);
        }
    }

    /// Loads a flat 16 MiB (or smaller) SPI NOR image file from disk.
    pub fn from_image_file(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        let mut data = vec![0xffu8; NOR_FLASH_SIZE];
        let copy_len = bytes.len().min(NOR_FLASH_SIZE);
        data[..copy_len].copy_from_slice(&bytes[..copy_len]);
        Some(Self {
            data,
            loaded_parts: vec![("image", 0, copy_len)],
        })
    }

    /// Persists the full SPI NOR buffer to disk.
    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, &self.data)
    }

    /// Parses the Actions `ACPT` partition table stored at `fw0_para` (`0x0000_1000`).
    ///
    /// Header (16 bytes): `magic="ACPT"`, `version: u16`, `table_size: u16`,
    /// `count: u16`, `entry_size: u16` (0x18 = 24 bytes), `reserved: u32`.
    /// Entry (24 bytes): `name[8], type: u8, file_id: u8, mirror_id: u8, flag: u8,
    /// offset: u32, size: u32, entry_offs: u32`.
    pub fn parse_acpt_table(&self) -> Vec<AcptEntry> {
        let base = NOR_FW0_PARA_OFFSET as usize;
        if base + 0x10 > self.data.len() || &self.data[base..base + 4] != b"ACPT" {
            return Vec::new();
        }
        let count = u16::from_le_bytes(self.data[base + 8..base + 10].try_into().unwrap()) as usize;
        let entry_sz = u16::from_le_bytes(self.data[base + 10..base + 12].try_into().unwrap()) as usize;
        let stride = if entry_sz >= 24 && entry_sz <= 64 { entry_sz } else { 0x18 };
        let max_entries = if count == 0 { 24 } else { count.min(48) };
        let mut out = Vec::new();
        for i in 0..max_entries {
            let off = base + 0x10 + i * stride;
            if off + 24 > self.data.len() {
                break;
            }
            let e = &self.data[off..off + 24];
            if e[..4] == [0; 4] || e[..4] == [0xff; 4] {
                break;
            }
            let name_end = e[..8].iter().position(|&b| b == 0).unwrap_or(8);
            let name = String::from_utf8_lossy(&e[..name_end]).into_owned();
            let part_type = e[8];
            let file_id = e[9];
            let mirror_id = e[10];
            let flag = e[11];
            let offset = u32::from_le_bytes(e[12..16].try_into().unwrap());
            let size = u32::from_le_bytes(e[16..20].try_into().unwrap());
            let entry_offs = u32::from_le_bytes(e[20..24].try_into().unwrap());
            if size == 0 && offset == 0 {
                continue;
            }
            out.push(AcptEntry {
                name,
                part_type,
                file_id,
                mirror_id,
                flag,
                offset,
                size,
                entry_offs,
            });
        }
        out
    }
}

pub const PTFS_BLOCK_SIZE: usize = 0x8000; // 32 KiB per cluster
pub const PTFS_ENTRY_STRIDE: usize = 0xf0; // 240 bytes per directory slot

#[derive(Debug, Clone)]
pub struct PtfsEntry {
    pub name: String,
    pub size: u32,
    pub blocks: Vec<u16>,
}

/// Parses an Actions `PTFS` (`udisk`) filesystem partition image (`part_40_udisk.bin`).
pub fn parse_ptfs(data: &[u8]) -> Option<Vec<PtfsEntry>> {
    if data.len() < 0x18 || &data[0..4] != b"PTFS" {
        return None;
    }
    let mut out = Vec::new();
    let mut off = 0x18usize;
    while off + 0x28 <= data.len().min(PTFS_BLOCK_SIZE) {
        let e = &data[off..off + PTFS_ENTRY_STRIDE.min(data.len() - off)];
        if e[0] == 0 || e[0] == 0xff {
            break;
        }
        let name_end = e[..32].iter().position(|&b| b == 0).unwrap_or(32);
        let name = String::from_utf8_lossy(&e[..name_end]).into_owned();
        let size = u32::from_le_bytes(e[32..36].try_into().ok()?);
        let need_blocks = (size as usize + PTFS_BLOCK_SIZE - 1) / PTFS_BLOCK_SIZE;
        let mut blocks = Vec::with_capacity(need_blocks);
        for i in 0..need_blocks {
            let bo = 40 + i * 2;
            if bo + 2 > e.len() {
                break;
            }
            let bid = u16::from_le_bytes([e[bo], e[bo + 1]]);
            if bid == 0 {
                break;
            }
            blocks.push(bid);
        }
        out.push(PtfsEntry { name, size, blocks });
        off += PTFS_ENTRY_STRIDE;
    }
    Some(out)
}

/// Packs `(name, bytes)` files into an Actions `PTFS` (`udisk`) partition image using
/// 1-based 32 KiB clusters (`bid >= 2`, leaving cluster `0x0000..0x8000` for the directory).
pub fn pack_ptfs(files: &[(String, Vec<u8>)], min_size: usize) -> Vec<u8> {
    let mut next_bid: usize = 2;
    let mut total_blocks = 1usize;
    for (_, bytes) in files {
        total_blocks += (bytes.len() + PTFS_BLOCK_SIZE - 1) / PTFS_BLOCK_SIZE;
    }
    let out_len = (total_blocks * PTFS_BLOCK_SIZE).max(min_size).max(PTFS_BLOCK_SIZE);
    let mut out = vec![0xffu8; out_len];
    out[0..0x18].fill(0);
    out[0..4].copy_from_slice(b"PTFS");
    out[8..12].copy_from_slice(&0x1fffu32.to_le_bytes());
    out[20..24].copy_from_slice(&((files.len() + 1) as u32).to_le_bytes());

    let mut dir_off = 0x18usize;
    for (name, bytes) in files {
        if dir_off + PTFS_ENTRY_STRIDE > PTFS_BLOCK_SIZE {
            break;
        }
        out[dir_off..dir_off + PTFS_ENTRY_STRIDE].fill(0);
        let nb = name.as_bytes();
        let copy_n = nb.len().min(31);
        out[dir_off..dir_off + copy_n].copy_from_slice(&nb[..copy_n]);
        out[dir_off + 32..dir_off + 36].copy_from_slice(&(bytes.len() as u32).to_le_bytes());

        let nblks = (bytes.len() + PTFS_BLOCK_SIZE - 1) / PTFS_BLOCK_SIZE;
        let mut rem = bytes.as_slice();
        for b_idx in 0..nblks {
            let bid = next_bid;
            next_bid += 1;
            let bo = dir_off + 40 + b_idx * 2;
            if bo + 2 > dir_off + PTFS_ENTRY_STRIDE {
                break;
            }
            out[bo..bo + 2].copy_from_slice(&(bid as u16).to_le_bytes());
            let dst_off = (bid - 1) * PTFS_BLOCK_SIZE;
            let take = rem.len().min(PTFS_BLOCK_SIZE);
            if dst_off + take <= out.len() {
                out[dst_off..dst_off + take].copy_from_slice(&rem[..take]);
                rem = &rem[take..];
            }
        }
        dir_off += PTFS_ENTRY_STRIDE;
    }
    out
}

/// Reads a `PtfsEntry`'s exact file bytes across its 1-based 32 KiB blocks (`(bid - 1) * 0x8000`).
pub fn read_ptfs_file(data: &[u8], entry: &PtfsEntry) -> Vec<u8> {
    let mut out = Vec::with_capacity(entry.size as usize);
    for &bid in &entry.blocks {
        if bid == 0 {
            break;
        }
        let start = (bid as usize - 1) * PTFS_BLOCK_SIZE;
        if start >= data.len() {
            break;
        }
        let remain = (entry.size as usize).saturating_sub(out.len());
        let take = remain.min(PTFS_BLOCK_SIZE).min(data.len() - start);
        out.extend_from_slice(&data[start..start + take]);
        if out.len() >= entry.size as usize {
            break;
        }
    }
    out
}

/// Reflected CRC-8/MAXIM lookup table verified against `v1.0.6` `0x100e_4ad0` (`0x101b_6ba4`).
const NVSR_CRC8_TBL: [u8; 32] = [
    0, 94, 188, 226, 97, 63, 221, 131, 194, 156, 126, 32, 163, 253, 31, 65,
    0, 157, 35, 190, 70, 219, 101, 248, 140, 17, 175, 50, 202, 87, 233, 116,
];

/// Actions `NVSR` CRC-8 (`0x100e_4ad0` on v1.0.6).
pub fn nvsr_crc8(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in data {
        c ^= b;
        c = NVSR_CRC8_TBL[(c & 0x0f) as usize] ^ NVSR_CRC8_TBL[((c >> 4) + 16) as usize];
    }
    c
}

/// Actions `NVSR` item name hash (`0x100c_f004` on v1.0.6): `(sum(name_bytes) & 0xff) ^ 0xa5`.
pub fn nvsr_hash(name_with_nul: &[u8]) -> u8 {
    let sum = name_with_nul.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    sum ^ 0xa5
}

/// Packs `(key, value)` pairs into a 4 KiB-aligned Actions `NVSR` NVRAM sector with exact
/// header CRC-8, item hash, and item CRC-8 verified against real hardware dumps.
pub fn pack_nvsr(items: &[(String, Vec<u8>)], seq: u8, total_size: usize) -> Vec<u8> {
    let sz = total_size.max(0x1000);
    let mut out = vec![0xffu8; sz];
    out[0..4].copy_from_slice(b"NVSR");
    out[4] = 0xff;
    out[6] = 0x01; // version
    out[7] = 0x00;
    out[8] = seq;
    out[9] = 0x10;
    out[10..12].copy_from_slice(&0x1000u16.to_le_bytes());
    out[12..16].copy_from_slice(&0u32.to_le_bytes());
    out[5] = nvsr_crc8(&out[6..16]);

    let mut off = 0x10usize;
    for (key, value) in items {
        let mut name = key.as_bytes().to_vec();
        if !name.ends_with(&[0]) {
            name.push(0);
        }
        let nlen = name.len();
        let dlen = value.len();
        let step = (8 + nlen + dlen + 15) & !15;
        if off + step > sz {
            break;
        }
        out[off] = 0x49;
        out[off + 1] = 0xff;
        out[off + 3] = nvsr_hash(&name);
        out[off + 4] = 0x00;
        out[off + 5] = nlen as u8;
        out[off + 6..off + 8].copy_from_slice(&(dlen as u16).to_le_bytes());
        out[off + 8..off + 8 + nlen].copy_from_slice(&name);
        out[off + 8 + nlen..off + 8 + nlen + dlen].copy_from_slice(value);
        out[off + 2] = nvsr_crc8(&out[off + 3..off + 8 + nlen + dlen]);
        off += step;
    }
    out
}

#[derive(Debug, Clone)]
pub struct NvsrEntry {
    pub sector_offset: u32,
    pub item_offset: u32,
    pub key: String,
    pub value: Vec<u8>,
}

/// Parses all valid Actions `NVSR` key-value records across every 4 KiB sector in a partition
/// (`nvram_fa1`, `nvram_fa2`, `nvram_us`).
pub fn parse_nvsr(data: &[u8]) -> Vec<NvsrEntry> {
    let mut out = Vec::new();
    let mut sec = 0usize;
    while sec + 0x10 <= data.len() {
        let sec_end = (sec + 0x1000).min(data.len());
        if &data[sec..sec + 4] == b"NVSR" {
            let mut off = sec + 0x10;
            while off + 8 <= sec_end {
                if data[off] != 0x49 || data[off + 1] != 0xff {
                    break;
                }
                let nlen = data[off + 5] as usize;
                let dlen = u16::from_le_bytes([data[off + 6], data[off + 7]]) as usize;
                let name_end = off + 8 + nlen;
                let val_end = name_end + dlen;
                if val_end > sec_end {
                    break;
                }
                let key_bytes = &data[off + 8..name_end];
                let k_trim = key_bytes.iter().position(|&b| b == 0).unwrap_or(key_bytes.len());
                let key = String::from_utf8_lossy(&key_bytes[..k_trim]).into_owned();
                let value = data[name_end..val_end].to_vec();
                out.push(NvsrEntry {
                    sector_offset: sec as u32,
                    item_offset: off as u32,
                    key,
                    value,
                });
                let step = (8 + nlen + dlen + 15) & !15;
                if step == 0 {
                    break;
                }
                off += step;
            }
        }
        sec += 0x1000;
    }
    out
}

#[derive(Debug, Clone)]
pub struct SdfsEntry {
    pub name: String,
    pub offset: u32,
    pub size: u32,
    pub checksum: u32,
}

/// Parses an Actions `sdfs.bin` filesystem partition (e.g. `fw0_sdfs`, `sdfs_k`).
pub fn parse_sdfs(data: &[u8]) -> Option<Vec<SdfsEntry>> {
    if data.len() < 0x20 || &data[0..8] != b"sdfs.bin" {
        return None;
    }
    let count = u32::from_le_bytes(data[12..16].try_into().ok()?) as usize;
    if count > 4096 || 0x20 + count * 0x20 > data.len() {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = 0x20 + i * 0x20;
        let e = &data[off..off + 0x20];
        let name_end = e[..12].iter().position(|&b| b == 0).unwrap_or(12);
        let name = String::from_utf8_lossy(&e[..name_end]).into_owned();
        let offset = u32::from_le_bytes(e[12..16].try_into().unwrap());
        let size = u32::from_le_bytes(e[16..20].try_into().unwrap());
        let checksum = u32::from_le_bytes(e[28..32].try_into().unwrap());
        out.push(SdfsEntry {
            name,
            offset,
            size,
            checksum,
        });
    }
    Some(out)
}

/// Actions `sdfs.bin` 32-bit little-endian word sum over complete 4-byte words.
pub fn sdfs_word_sum(data: &[u8]) -> u32 {
    data.chunks_exact(4).fold(0u32, |acc, c| {
        acc.wrapping_add(u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
    })
}

/// Packs `(filename, bytes)` entries into a valid Actions `sdfs.bin` image with exact
/// per-file, directory (`+0x18`), and data-region (`+0x1c`) 32-bit word checksums.
pub fn pack_sdfs(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let count = files.len();
    let dir_end = 0x20 + count * 0x20;
    let data_start = (dir_end + 0x1f) & !0x1f;
    let mut out = vec![0u8; data_start];
    out[0..8].copy_from_slice(b"sdfs.bin");
    out[12..16].copy_from_slice(&(count as u32).to_le_bytes());

    let mut cur_off = data_start;
    for (i, (name, bytes)) in files.iter().enumerate() {
        let ent = 0x20 + i * 0x20;
        let nb = name.as_bytes();
        let copy_n = nb.len().min(11);
        out[ent..ent + copy_n].copy_from_slice(&nb[..copy_n]);
        out[ent + 12..ent + 16].copy_from_slice(&(cur_off as u32).to_le_bytes());
        out[ent + 16..ent + 20].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        let fck = sdfs_word_sum(bytes);
        out[ent + 28..ent + 32].copy_from_slice(&fck.to_le_bytes());

        let padded_end = (cur_off + bytes.len() + 0x1f) & !0x1f;
        out.resize(padded_end, 0);
        out[cur_off..cur_off + bytes.len()].copy_from_slice(bytes);
        cur_off = padded_end;
    }

    let total_size = out.len();
    let dir_ck = sdfs_word_sum(&out[0x20..dir_end]);
    let data_ck = sdfs_word_sum(&out[dir_end..total_size]);
    out[16..20].copy_from_slice(&(total_size as u32).to_le_bytes());
    out[24..28].copy_from_slice(&dir_ck.to_le_bytes());
    out[28..32].copy_from_slice(&data_ck.to_le_bytes());
    out
}

#[derive(Debug, Clone)]
pub struct AcptEntry {
    pub name: String,
    pub part_type: u8,
    pub file_id: u8,
    pub mirror_id: u8,
    pub flag: u8,
    pub offset: u32,
    pub size: u32,
    pub entry_offs: u32,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nor_program_is_one_to_zero_and_erase_restores_ff() {
        let mut img = NorFlashImage {
            data: vec![0xffu8; 0x2000],
            loaded_parts: Vec::new(),
        };
        img.program_nor(0x100, &[0b1111_0000, 0b1010_1010]);
        assert_eq!(&img.data[0x100..0x102], &[0b1111_0000, 0b1010_1010]);
        img.program_nor(0x100, &[0b0101_1111, 0b1100_1100]);
        assert_eq!(&img.data[0x100..0x102], &[0b0101_0000, 0b1000_1000]);
        img.erase(0x000, 0x1000);
        assert_eq!(&img.data[0x100..0x102], &[0xff, 0xff]);
    }

    #[test]
    fn nor_save_and_reload_persists_bytes() {
        let path = PathBuf::from("/tmp/opencode/test_nor_persist.img");
        let mut img = NorFlashImage {
            data: vec![0xffu8; 0x4000],
            loaded_parts: Vec::new(),
        };
        img.program_nor(0x2000, b"KRONO-OS");
        img.save_to_file(&path).expect("save nor image");
        let loaded = NorFlashImage::from_image_file(&path).expect("reload nor image");
        assert_eq!(&loaded.data[0x2000..0x2008], b"KRONO-OS");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn parse_acpt_table_reads_synthetic_and_real_dump() {
        let mut data = vec![0xffu8; NOR_FLASH_SIZE];
        let base = NOR_FW0_PARA_OFFSET as usize;
        data[base..base + 4].copy_from_slice(b"ACPT");
        data[base + 8..base + 10].copy_from_slice(&2u16.to_le_bytes());
        data[base + 10..base + 12].copy_from_slice(&0x18u16.to_le_bytes());
        let write_ent = |buf: &mut [u8], idx: usize, name: &[u8], off: u32, sz: u32| {
            let s = base + 0x10 + idx * 0x18;
            buf[s..s + 8].fill(0);
            buf[s..s + name.len()].copy_from_slice(name);
            buf[s + 12..s + 16].copy_from_slice(&off.to_le_bytes());
            buf[s + 16..s + 20].copy_from_slice(&sz.to_le_bytes());
            buf[s + 20..s + 24].copy_from_slice(&off.to_le_bytes());
        };
        write_ent(&mut data, 0, b"fw0_sys", 0x0002_4000, 0x0021_0000);
        write_ent(&mut data, 1, b"nvram_us", 0x0024_1000, 0x0000_2000);
        let img = NorFlashImage { data, loaded_parts: Vec::new() };
        let entries = img.parse_acpt_table();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "fw0_sys");
        assert_eq!(entries[0].offset, 0x0002_4000);
        assert_eq!(entries[1].name, "nvram_us");
        assert_eq!(entries[1].size, 0x2000);

        let real_para = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_2_fw0_para.bin"));
        if real_para.exists() {
            let bytes = fs::read(real_para).unwrap();
            let mut rdata = vec![0xffu8; NOR_FLASH_SIZE];
            rdata[base..base + bytes.len()].copy_from_slice(&bytes);
            let rimg = NorFlashImage { data: rdata, loaded_parts: Vec::new() };
            let rent = rimg.parse_acpt_table();
            assert_eq!(rent.len(), 16);
            assert_eq!(rent[0].name, "fw0_boot");
            assert_eq!(rent[5].name, "fw0_sys");
            assert_eq!(rent[5].offset, 0x0002_4000);
            assert_eq!(rent[15].name, "user");
            assert_eq!(rent[15].offset + rent[15].size, 0x0100_0000);
        }
    }

    #[test]
    fn parse_sdfs_reads_synthetic_and_real_dumps() {
        let mut buf = vec![0u8; 0x100];
        buf[0..8].copy_from_slice(b"sdfs.bin");
        buf[12..16].copy_from_slice(&1u32.to_le_bytes());
        buf[0x20..0x28].copy_from_slice(b"test.txt");
        buf[0x2c..0x30].copy_from_slice(&0x40u32.to_le_bytes());
        buf[0x30..0x34].copy_from_slice(&5u32.to_le_bytes());
        buf[0x3c..0x40].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        buf[0x40..0x45].copy_from_slice(b"hello");
        let entries = parse_sdfs(&buf).expect("parse synthetic sdfs");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "test.txt");
        assert_eq!(entries[0].offset, 0x40);
        assert_eq!(entries[0].size, 5);
        assert_eq!(entries[0].checksum, 0x1234_5678);

        let fw_sdfs = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_5_fw0_sdfs.bin"));
        if fw_sdfs.exists() {
            let b = fs::read(fw_sdfs).unwrap();
            let ents = parse_sdfs(&b).expect("parse real fw0_sdfs");
            assert_eq!(ents.len(), 9);
            assert!(ents.iter().any(|e| e.name == "bt_rf.bin"));
        }
        let sdfs_k = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_20_sdfs_k.bin"));
        if sdfs_k.exists() {
            let b = fs::read(sdfs_k).unwrap();
            let ents = parse_sdfs(&b).expect("parse real sdfs_k");
            assert_eq!(ents.len(), 20);
            assert!(ents.iter().any(|e| e.name == "logo.res"));
            for e in &ents {
                let s = e.offset as usize;
                let end = s + e.size as usize;
                assert_eq!(sdfs_word_sum(&b[s..end]), e.checksum, "sdfs checksum mismatch for {}", e.name);
            }
        }
    }

    #[test]
    fn pack_sdfs_round_trips_with_exact_checksums() {
        let input = vec![
            (String::from("hello.txt"), b"1234567890".to_vec()),
            (String::from("cfg.bin"), vec![0xaa, 0xbb, 0xcc, 0xdd, 0xee]),
        ];
        let packed = pack_sdfs(&input);
        let parsed = parse_sdfs(&packed).expect("parse packed sdfs");
        assert_eq!(parsed.len(), 2);
        let dir_end = 0x20 + parsed.len() * 0x20;
        let hdr_dir_ck = u32::from_le_bytes(packed[24..28].try_into().unwrap());
        let hdr_data_ck = u32::from_le_bytes(packed[28..32].try_into().unwrap());
        assert_eq!(hdr_dir_ck, sdfs_word_sum(&packed[0x20..dir_end]));
        assert_eq!(hdr_data_ck, sdfs_word_sum(&packed[dir_end..]));
        for (i, (name, bytes)) in input.iter().enumerate() {
            assert_eq!(&parsed[i].name, name);
            let s = parsed[i].offset as usize;
            let end = s + parsed[i].size as usize;
            assert_eq!(&packed[s..end], bytes.as_slice());
            assert_eq!(parsed[i].checksum, sdfs_word_sum(bytes));
        }
    }

    #[test]
    fn parse_nvsr_reads_synthetic_and_real_dumps() {
        let mut buf = vec![0xffu8; 0x2000];
        // Valid NVSR in sector 1 (0x1000), just like real nvram_us.
        buf[0x1000..0x1004].copy_from_slice(b"NVSR");
        let key = b"BIND_STATUS\0";
        let val = b"true";
        buf[0x1010] = 0x49;
        buf[0x1011] = 0xff;
        buf[0x1015] = key.len() as u8;
        buf[0x1016..0x1018].copy_from_slice(&(val.len() as u16).to_le_bytes());
        buf[0x1018..0x1018 + key.len()].copy_from_slice(key);
        buf[0x1018 + key.len()..0x1018 + key.len() + val.len()].copy_from_slice(val);
        let ents = parse_nvsr(&buf);
        assert_eq!(ents.len(), 1);
        assert_eq!(ents[0].sector_offset, 0x1000);
        assert_eq!(ents[0].key, "BIND_STATUS");
        assert_eq!(ents[0].value, b"true");

        let real_us = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_8_nvram_us.bin"));
        if real_us.exists() {
            let b = fs::read(real_us).unwrap();
            let r = parse_nvsr(&b);
            assert!(r.iter().any(|e| e.key == "BIND_STATUS" && e.value == b"true"));
            assert!(r.iter().any(|e| e.key == "SN_STATUS" && e.value == b"true"));
        }
        let real_fa2 = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_7_nvram_fa2.bin"));
        if real_fa2.exists() {
            let b = fs::read(real_fa2).unwrap();
            let r = parse_nvsr(&b);
            assert!(r.iter().any(|e| e.key == "BT_LE_NAME" && e.value == b"Btalk 3 GPS"));
        }
    }

    #[test]
    fn parse_ptfs_reads_synthetic_and_real_udisk() {
        let mut img = vec![0xffu8; PTFS_BLOCK_SIZE * 3];
        img[0..4].copy_from_slice(b"PTFS");
        img[0x18..0x20].copy_from_slice(b"test.bin");
        img[0x20..0x38].fill(0);
        img[0x38..0x3c].copy_from_slice(&5u32.to_le_bytes());
        img[0x40..0x42].copy_from_slice(&2u16.to_le_bytes());
        img[0x18 + PTFS_ENTRY_STRIDE] = 0;
        img[PTFS_BLOCK_SIZE..PTFS_BLOCK_SIZE + 5].copy_from_slice(b"KRONO");
        let ents = parse_ptfs(&img).expect("parse synthetic ptfs");
        assert_eq!(ents.len(), 1);
        assert_eq!(ents[0].name, "test.bin");
        assert_eq!(read_ptfs_file(&img, &ents[0]), b"KRONO");

        let real_udisk = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_40_udisk.bin"));
        if real_udisk.exists() {
            let b = fs::read(real_udisk).unwrap();
            let r = parse_ptfs(&b).expect("parse real udisk PTFS");
            assert!(r.len() >= 2);
            assert_eq!(r[0].name, "CW06G_187_04@LC.bin");
            assert_eq!(r[1].name, "/creek/dial.bin");
            let dial = read_ptfs_file(&b, &r[1]);
            assert_eq!(dial.len(), r[1].size as usize);
            assert!(dial.starts_with(b"Krono_PipBoy3000_01"));
        }
    }

    #[test]
    fn pack_ptfs_round_trips_real_udisk_files() {
        let mut files = vec![
            (String::from("a.bin"), vec![0x11u8; PTFS_BLOCK_SIZE + 123]),
            (String::from("/creek/dial.bin"), b"Krono_PipBoy3000_01".to_vec()),
        ];
        let packed = pack_ptfs(&files, PTFS_BLOCK_SIZE * 4);
        let parsed = parse_ptfs(&packed).expect("parse packed ptfs");
        assert_eq!(parsed.len(), 2);
        assert_eq!(read_ptfs_file(&packed, &parsed[0]), files[0].1);
        assert_eq!(read_ptfs_file(&packed, &parsed[1]), files[1].1);

        let real_udisk = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_40_udisk.bin"));
        if real_udisk.exists() {
            let b = fs::read(real_udisk).unwrap();
            let orig = parse_ptfs(&b).expect("parse real udisk");
            files = orig.iter().map(|e| (e.name.clone(), read_ptfs_file(&b, e))).collect();
            let repacked = pack_ptfs(&files, b.len());
            let r_parsed = parse_ptfs(&repacked).expect("parse repacked udisk");
            assert_eq!(r_parsed.len(), orig.len());
            for (i, (name, bytes)) in files.iter().enumerate() {
                assert_eq!(&r_parsed[i].name, name);
                assert_eq!(&read_ptfs_file(&repacked, &r_parsed[i]), bytes);
            }
        }
    }

    #[test]
    fn pack_nvsr_matches_all_real_hardware_crc_and_hash_bytes() {
        // Round-trip pack + parse
        let items = vec![
            (String::from("TONE_VOLUME"), b"8\0".to_vec()),
            (String::from("BIND_STATUS"), b"true".to_vec()),
        ];
        let packed = pack_nvsr(&items, 1, 0x1000);
        assert_eq!(packed[5], nvsr_crc8(&packed[6..16]));
        let parsed = parse_nvsr(&packed);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].key, "TONE_VOLUME");
        assert_eq!(parsed[0].value, b"8\0");
        assert_eq!(parsed[1].key, "BIND_STATUS");
        assert_eq!(parsed[1].value, b"true");

        // Verify EVERY real NVSR sector header and EVERY item hash + CRC-8 across all 3 dumps!
        for fname in ["part_6_nvram_fa1.bin", "part_7_nvram_fa2.bin", "part_8_nvram_us.bin"] {
            let p = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures")).join(fname);
            if !p.exists() {
                continue;
            }
            let b = fs::read(&p).unwrap();
            let mut sec = 0usize;
            while sec + 0x10 <= b.len() {
                if &b[sec..sec + 4] == b"NVSR" {
                    assert_eq!(b[sec + 5], nvsr_crc8(&b[sec + 6..sec + 16]), "{fname} hdr crc");
                    let mut off = sec + 0x10;
                    while off + 8 <= (sec + 0x1000).min(b.len()) && b[off] == 0x49 && b[off + 1] == 0xff {
                        let nlen = b[off + 5] as usize;
                        let dlen = u16::from_le_bytes([b[off + 6], b[off + 7]]) as usize;
                        let name = &b[off + 8..off + 8 + nlen];
                        assert_eq!(b[off + 3], nvsr_hash(name), "{fname} @0x{off:x} hash");
                        assert_eq!(b[off + 2], nvsr_crc8(&b[off + 3..off + 8 + nlen + dlen]), "{fname} @0x{off:x} crc");
                        off += (8 + nlen + dlen + 15) & !15;
                    }
                }
                sec += 0x1000;
            }
        }
    }

    #[test]
    fn parse_mbrec_reads_real_fw0_boot() {
        let p = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../captures/part_1_fw0_boot.bin"
        ));
        if !p.is_file() {
            return;
        }
        let raw = fs::read(p).expect("read fw0_boot");
        let hdr = parse_mbrec_header(&raw).expect("parse ACTHHTCA mbrec header");
        assert_eq!(hdr.name, "mbrec");
        assert_eq!(hdr.load_addr, 0x2ff7_0000);
        assert_eq!(hdr.entry_addr, 0x2ff7_0039);
        assert_eq!(hdr.hdr_size, 0x38);
        assert_eq!(hdr.payload_size, 0x0e34);
        assert_eq!(hdr.chip_tag, "5128");
    }
}

/// Parsed Actions `ACTHHTCA` (`mbrec`) bootloader header stored at `fw0_boot` (`0x0000_0000`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MbrecHeader {
    pub load_addr: u32,
    pub name: String,
    pub entry_addr: u32,
    pub payload_size: u32,
    pub hdr_size: u32,
    pub version: u32,
    pub chip_tag: String,
}

pub fn parse_mbrec_header(raw: &[u8]) -> Option<MbrecHeader> {
    if raw.len() < 0x38 || &raw[0..8] != b"ACTHHTCA" {
        return None;
    }
    let u32_le = |o: usize| u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]);
    let cstr = |s: &[u8]| {
        let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
        String::from_utf8_lossy(&s[..end]).into_owned()
    };
    Some(MbrecHeader {
        load_addr: u32_le(0x08),
        name: cstr(&raw[0x0c..0x14]),
        entry_addr: u32_le(0x14),
        payload_size: u32_le(0x18),
        hdr_size: u32_le(0x24),
        version: u32_le(0x28),
        chip_tag: cstr(&raw[0x30..0x34]),
    })
}
