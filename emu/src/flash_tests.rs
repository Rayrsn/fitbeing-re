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
