use super::*;
use unicorn_engine::unicorn_const::{Arch, Mode};

#[test]
fn rom_strrchr_and_strtok_r_match_c_semantics() {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
    install_virtual_rom(&mut uc).unwrap();
    uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
    uc.mem_write(0x2ff0_0000, b"a:b:c\0").unwrap();
    // strrchr("a:b:c", ':') -> 0x2ff0_0003
    uc.reg_write(RegisterARM::R0, 0x2ff0_0000).unwrap();
    uc.reg_write(RegisterARM::R1, b':' as u64).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x3c);
    assert_eq!(uc.reg_read(RegisterARM::R0).unwrap(), 0x2ff0_0003);

    // strtok_r("x,y,z", ",", &save)
    uc.mem_write(0x2ff0_0100, b"x,y,z\0").unwrap();
    uc.mem_write(0x2ff0_0200, b",\0").unwrap();
    uc.mem_write(0x2ff0_0300, &0u32.to_le_bytes()).unwrap();
    uc.reg_write(RegisterARM::R0, 0x2ff0_0100).unwrap();
    uc.reg_write(RegisterARM::R1, 0x2ff0_0200).unwrap();
    uc.reg_write(RegisterARM::R2, 0x2ff0_0300).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
    assert_eq!(read_c_string(&uc, uc.reg_read(RegisterARM::R0).unwrap(), 16), "x");
    uc.reg_write(RegisterARM::R0, 0).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
    assert_eq!(read_c_string(&uc, uc.reg_read(RegisterARM::R0).unwrap(), 16), "y");
    uc.reg_write(RegisterARM::R0, 0).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
    assert_eq!(read_c_string(&uc, uc.reg_read(RegisterARM::R0).unwrap(), 16), "z");
    uc.reg_write(RegisterARM::R0, 0).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0x50);
    assert_eq!(uc.reg_read(RegisterARM::R0).unwrap(), 0);
}

#[test]
fn rom_sw_cos30_and_sin30_return_q30_values() {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
    install_virtual_rom(&mut uc).unwrap();
    let q30 = 1i32 << 30;
    let call = |uc: &mut Unicorn<()>, slot: u64, angle: u64| -> i32 {
        uc.reg_write(RegisterARM::R0, angle).unwrap();
        handle_rom_stub(uc, ROM_STUB_BASE + slot);
        uc.reg_read(RegisterARM::R0).unwrap() as u32 as i32
    };
    assert_eq!(call(&mut uc, 0xc0, 0), q30);
    assert_eq!(call(&mut uc, 0xc4, 0), 0);
    assert_eq!(call(&mut uc, 0xc0, 900), 0);
    assert_eq!(call(&mut uc, 0xc4, 900), q30);
    assert_eq!(call(&mut uc, 0xc0, 1800), -q30);
    assert_eq!(call(&mut uc, 0xc4, 1800), 0);
    assert_eq!(call(&mut uc, 0xc0, 2700), 0);
    assert_eq!(call(&mut uc, 0xc4, 2700), -q30);
    assert_eq!(call(&mut uc, 0xc0, 3600), q30);
}

#[test]
fn rom_sw_blend_a8_over_rgb565_blends_zero_half_and_full_alpha() {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
    install_virtual_rom(&mut uc).unwrap();
    uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
    // 3 RGB565 pixels initialized to black (0x0000)
    let dst = 0x2ff0_0100u32;
    let mask = 0x2ff0_0200u32;
    let sp = 0x2ff0_0300u32;
    uc.mem_write(dst as u64, &[0u8; 6]).unwrap();
    uc.mem_write(mask as u64, &[0u8, 128u8, 255u8]).unwrap();
    uc.mem_write(sp as u64, &3u32.to_le_bytes()).unwrap(); // mask_stride
    uc.mem_write((sp + 4) as u64, &3u32.to_le_bytes()).unwrap(); // w
    uc.mem_write((sp + 8) as u64, &1u32.to_le_bytes()).unwrap(); // h
    uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
    uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
    uc.reg_write(RegisterARM::R1, mask as u64).unwrap();
    uc.reg_write(RegisterARM::R2, 0xffff_0000u64).unwrap(); // opaque red
    uc.reg_write(RegisterARM::R3, 6u64).unwrap(); // dst_stride
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xa0);
    let out = uc.mem_read_as_vec(dst as u64, 6).unwrap();
    let p0 = u16::from_le_bytes([out[0], out[1]]);
    let p1 = u16::from_le_bytes([out[2], out[3]]);
    let p2 = u16::from_le_bytes([out[4], out[5]]);
    assert_eq!(p0, 0x0000); // alpha 0 -> unchanged
    assert!(p1 > 0 && p1 < 0xf800); // alpha 128 -> half red
    assert_eq!(p2, 0xf800); // alpha 255 -> full red
}

#[test]
fn rom_sw_rotate_point_rotates_90_degrees_around_pivot() {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
    install_virtual_rom(&mut uc).unwrap();
    uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
    let ox = 0x2ff0_0100u32;
    let oy = 0x2ff0_0104u32;
    let sp = 0x2ff0_0200u32;
    // Rotate (20, 10) by +90 deg around pivot (10, 10) with scale=256 (1.0), shift=8 -> (10, 20)
    for (i, w) in [10i32, 10, 900, 256, 256, 8].iter().enumerate() {
        uc.mem_write((sp + (i * 4) as u32) as u64, &w.to_le_bytes()).unwrap();
    }
    uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
    uc.reg_write(RegisterARM::R0, ox as u64).unwrap();
    uc.reg_write(RegisterARM::R1, oy as u64).unwrap();
    uc.reg_write(RegisterARM::R2, 20).unwrap();
    uc.reg_write(RegisterARM::R3, 10).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xc8);
    assert_eq!(read_u32_le(&uc, ox as u64) as i32, 10);
    assert_eq!(read_u32_le(&uc, oy as u64) as i32, 20);
}

#[test]
fn rom_sw_blend_argb8565_over_rgb565_blends_alpha() {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
    install_virtual_rom(&mut uc).unwrap();
    uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
    let dst = 0x2ff0_0100u32;
    let src = 0x2ff0_0200u32;
    let sp = 0x2ff0_0300u32;
    // 3 RGB565 black pixels
    uc.mem_write(dst as u64, &[0u8; 6]).unwrap();
    // 3 ARGB8565 pixels (RGB565 LE + alpha): pure green (0x07e0) at alpha 0, 128, 255
    let mut s_buf = [0u8; 9];
    for (i, a) in [0u8, 128u8, 255u8].iter().enumerate() {
        s_buf[i * 3..i * 3 + 2].copy_from_slice(&0x07e0u16.to_le_bytes());
        s_buf[i * 3 + 2] = *a;
    }
    uc.mem_write(src as u64, &s_buf).unwrap();
    uc.mem_write(sp as u64, &3u32.to_le_bytes()).unwrap(); // w
    uc.mem_write((sp + 4) as u64, &1u32.to_le_bytes()).unwrap(); // h
    uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
    uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
    uc.reg_write(RegisterARM::R1, src as u64).unwrap();
    uc.reg_write(RegisterARM::R2, 6).unwrap(); // dst_stride
    uc.reg_write(RegisterARM::R3, 9).unwrap(); // src_stride
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xa8);
    let out = uc.mem_read_as_vec(dst as u64, 6).unwrap();
    let p0 = u16::from_le_bytes([out[0], out[1]]);
    let p1 = u16::from_le_bytes([out[2], out[3]]);
    let p2 = u16::from_le_bytes([out[4], out[5]]);
    assert_eq!(p0, 0x0000);
    assert!(p1 > 0 && p1 < 0x07e0);
    assert_eq!(p2, 0x07e0);
}

#[test]
fn rom_sw_blend_transform_rgb565_and_argb8565_copy_and_blend() {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).unwrap();
    install_virtual_rom(&mut uc).unwrap();
    uc.mem_map(0x2ff0_0000, 0x1000, Prot::ALL).unwrap();
    let mat = 0x2ff0_0400u32;
    let sp = 0x2ff0_0300u32;
    // Identity transform: angle=0, scale=(256, 256), pivot=(0, 0)
    for (i, w) in [0i32, 0, 0, 256, 256].iter().enumerate() {
        uc.mem_write((sp + (i * 4) as u32) as u64, &w.to_le_bytes()).unwrap();
    }
    uc.mem_write((sp + 16) as u64, &mat.to_le_bytes()).unwrap();
    uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xd0);

    // Set up 11-arg transform blit stack: src_w=2, src_h=1, x1=0, y1=0, w=2, h=1, mat_ptr=mat
    for (i, w) in [2u32, 1, 0, 0, 2, 1, mat].iter().enumerate() {
        uc.mem_write((sp + (i * 4) as u32) as u64, &w.to_le_bytes()).unwrap();
    }
    let dst = 0x2ff0_0100u32;
    let src = 0x2ff0_0200u32;
    // 1. 0x70d4 RGB565 identity transform copy
    uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
    let mut s565 = [0u8; 4];
    s565[0..2].copy_from_slice(&0xf800u16.to_le_bytes());
    s565[2..4].copy_from_slice(&0x001fu16.to_le_bytes());
    uc.mem_write(src as u64, &s565).unwrap();
    uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
    uc.reg_write(RegisterARM::R1, src as u64).unwrap();
    uc.reg_write(RegisterARM::R2, 4).unwrap();
    uc.reg_write(RegisterARM::R3, 4).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xd4);
    assert_eq!(uc.mem_read_as_vec(dst as u64, 4).unwrap(), s565);

    // 2. 0x70dc ARGB8565 identity transform blend (px0 alpha=0, px1 alpha=255 green)
    uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
    let mut s8565 = [0u8; 6];
    s8565[0..2].copy_from_slice(&0xf800u16.to_le_bytes());
    s8565[2] = 0; // transparent
    s8565[3..5].copy_from_slice(&0x07e0u16.to_le_bytes());
    s8565[5] = 255; // opaque green
    uc.mem_write(src as u64, &s8565).unwrap();
    uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
    uc.reg_write(RegisterARM::R1, src as u64).unwrap();
    uc.reg_write(RegisterARM::R2, 4).unwrap();
    uc.reg_write(RegisterARM::R3, 6).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xdc);
    let out = uc.mem_read_as_vec(dst as u64, 4).unwrap();
    assert_eq!(u16::from_le_bytes([out[0], out[1]]), 0x0000);
    assert_eq!(u16::from_le_bytes([out[2], out[3]]), 0x07e0);

    // 3. 0x70b0 (cf=21 direct) & 0x70e4 (cf=21 transform) — real silicon ARGB6666!
    //    Pack (A=0, R=0x3f, G=0, B=0) and (A=0x3f, R=0, G=0x3f, B=0) into 24-bit LE:
    let px_a0: u32 = 0x3f << 12;
    let px_green: u32 = (0x3f << 18) | (0x3f << 6);
    let src_6666 = [
        px_a0.to_le_bytes()[0], px_a0.to_le_bytes()[1], px_a0.to_le_bytes()[2],
        px_green.to_le_bytes()[0], px_green.to_le_bytes()[1], px_green.to_le_bytes()[2],
    ];
    uc.mem_write(src as u64, &src_6666).unwrap();
    uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
    uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xe4);
    let out_e4 = uc.mem_read_as_vec(dst as u64, 4).unwrap();
    assert_eq!(u16::from_le_bytes([out_e4[0], out_e4[1]]), 0x0000);
    assert_eq!(u16::from_le_bytes([out_e4[2], out_e4[3]]), 0x07e0);

    uc.mem_write(dst as u64, &[0u8; 4]).unwrap();
    uc.reg_write(RegisterARM::R0, dst as u64).unwrap();
    uc.mem_write(sp as u64, &2u32.to_le_bytes()).unwrap(); // w
    uc.mem_write((sp + 4) as u64, &1u32.to_le_bytes()).unwrap(); // h
    handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xb0);
    let out_b0 = uc.mem_read_as_vec(dst as u64, 4).unwrap();
    assert_eq!(u16::from_le_bytes([out_b0[0], out_b0[1]]), 0x0000);
    assert_eq!(u16::from_le_bytes([out_b0[2], out_b0[3]]), 0x07e0);
}

#[test]
fn rom_70b0_argb6666_matches_real_silicon_maskrom() {
    let rom_path = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../captures/maskrom_64k.bin"
    ));
    if !rom_path.is_file() {
        return;
    }
    let real_rom = std::fs::read(rom_path).expect("read maskrom_64k.bin");
    assert_eq!(real_rom.len(), 65_536);

    let mut uc = Unicorn::new(unicorn_engine::unicorn_const::Arch::ARM, unicorn_engine::unicorn_const::Mode::THUMB | unicorn_engine::unicorn_const::Mode::MCLASS).unwrap();
    uc.mem_map(0x0000_0000, 0x1_0000, Prot::ALL).unwrap();
    uc.mem_write(0x0000_0000, &real_rom).unwrap();
    uc.mem_map(0x2ff0_0000, 0x1_0000, Prot::ALL).unwrap();

    let sp = 0x2ff0_f000u32;
    let dst_si = 0x2ff0_0100u32;
    let dst_rs = 0x2ff0_0200u32;
    let src = 0x2ff0_0300u32;
    let sentinel = 0x0000_fffeu32;
    uc.mem_write(sp as u64, &8u32.to_le_bytes()).unwrap(); // w = 8
    uc.mem_write((sp + 4) as u64, &1u32.to_le_bytes()).unwrap(); // h = 1

    let alphas: [u32; 8] = [0, 1, 15, 31, 32, 48, 62, 63];
    let src_colors: [(u32, u32, u32); 8] = [
        (0x3f, 0x00, 0x00), (0x00, 0x3f, 0x00), (0x00, 0x00, 0x3f), (0x3f, 0x3f, 0x3f),
        (0x25, 0x1a, 0x0d), (0x12, 0x2b, 0x34), (0x39, 0x07, 0x2e), (0x1f, 0x1f, 0x1f),
    ];
    let mut s_bytes = Vec::with_capacity(24);
    for (&a, &(r, g, b)) in alphas.iter().zip(src_colors.iter()) {
        let p = (a << 18) | (r << 12) | (g << 6) | b;
        s_bytes.extend_from_slice(&p.to_le_bytes()[..3]);
    }
    uc.mem_write(src as u64, &s_bytes).unwrap();

    for &bg in &[0x0000u16, 0xffff, 0xf800, 0x07e0, 0x001f, 0x5aa5] {
        let mut bg_row = Vec::with_capacity(16);
        for _ in 0..8 {
            bg_row.extend_from_slice(&bg.to_le_bytes());
        }
        uc.mem_write(dst_si as u64, &bg_row).unwrap();
        uc.mem_write(dst_rs as u64, &bg_row).unwrap();

        // Run REAL ATS3085S silicon routine at 0x70b0 -> 0x7b41 in Unicorn!
        let entry = u32::from_le_bytes(real_rom[0x70b0..0x70b4].try_into().unwrap());
        uc.reg_write(RegisterARM::R0, dst_si as u64).unwrap();
        uc.reg_write(RegisterARM::R1, src as u64).unwrap();
        uc.reg_write(RegisterARM::R2, 16).unwrap();
        uc.reg_write(RegisterARM::R3, 24).unwrap();
        uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
        uc.reg_write(RegisterARM::LR, (sentinel | 1) as u64).unwrap();
        uc.emu_start(entry as u64, sentinel as u64, 0, 100_000).unwrap();

        // Run our Rust stub!
        uc.reg_write(RegisterARM::R0, dst_rs as u64).unwrap();
        uc.reg_write(RegisterARM::R1, src as u64).unwrap();
        uc.reg_write(RegisterARM::R2, 16).unwrap();
        uc.reg_write(RegisterARM::R3, 24).unwrap();
        uc.reg_write(RegisterARM::SP, sp as u64).unwrap();
        handle_rom_stub(&mut uc, ROM_STUB_BASE + 0xb0);

        let si_out = uc.mem_read_as_vec(dst_si as u64, 16).unwrap();
        let rs_out = uc.mem_read_as_vec(dst_rs as u64, 16).unwrap();
        assert_eq!(rs_out, si_out, "mismatch vs real silicon 0x70b0 for bg=0x{bg:04x}");
    }
}
