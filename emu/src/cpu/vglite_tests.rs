use super::*;

#[test]
fn parses_state_draw_event_and_end_qwords() {
    let mut buf = Vec::new();
    let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
        v.extend_from_slice(&w0.to_le_bytes());
        v.extend_from_slice(&w1.to_le_bytes());
    };
    // STATE addr=0x0a10, count=3 (1 inline word + 1 extra qword skipped)
    push_qw(&mut buf, (0x01 << 27) | (3 << 16) | 0x0a10, 0x1111_1111);
    push_qw(&mut buf, 0x2222_2222, 0x3333_3333);
    // DRAW count=4
    push_qw(&mut buf, (0x05 << 27) | 4, 0);
    // EVENT id=2
    push_qw(&mut buf, 0x08 << 27, 2);
    // END
    push_qw(&mut buf, 0x00, 0);
    // Trailing garbage after END must not be parsed
    push_qw(&mut buf, 0x05 << 27, 0);

    let sum = parse_vglite_cmdbuf(&buf, 6);
    assert!(sum.ended);
    assert_eq!(sum.states, 3);
    assert_eq!(sum.state_regs.get(&0x0a10), Some(&0x1111_1111));
    assert_eq!(sum.state_regs.get(&0x0a11), Some(&0x2222_2222));
    assert_eq!(sum.state_regs.get(&0x0a12), Some(&0x3333_3333));
    assert_eq!(sum.draws, 1);
    assert_eq!(sum.events, 1);
    assert_eq!(sum.cmds, 4);
    assert_eq!(sum.parsed[0], VgCmd::State { addr: 0x0a10, count: 3 });
    assert_eq!(sum.parsed[1], VgCmd::Draw { count: 4 });
    assert_eq!(sum.parsed[2], VgCmd::Event { event_id: 2 });
    assert_eq!(sum.parsed[3], VgCmd::End);
}

#[test]
fn exec_solid_fill_rgb565_writes_expected_pixels_to_shared_bus() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let fb = 0x3800_1000u32;
    let px_count = exec_solid_fill_rgb565(&bus, fb, 8, 4, 2, 0xffff_0000);
    assert_eq!(px_count, 8);
    let mut out = [0u8; 16];
    assert!(bus.mem_read(fb as u64, &mut out));
    for chunk in out.chunks_exact(2) {
        assert_eq!(u16::from_le_bytes([chunk[0], chunk[1]]), 0xf800);
    }
}

#[test]
fn execute_vglite_submission_runs_state_and_draw_fill() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let cmd_addr = 0x3800_0400u32;
    let fb = 0x3800_2000u32;
    let mut buf = Vec::new();
    let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
        v.extend_from_slice(&w0.to_le_bytes());
        v.extend_from_slice(&w1.to_le_bytes());
    };
    // STATE 4 regs starting at 0x0a10: dst, stride, (h<<16)|w, argb_color (green)
    push_qw(&mut buf, (0x01 << 27) | (4 << 16) | 0x0a10, fb);
    push_qw(&mut buf, 8, (2 << 16) | 4);
    push_qw(&mut buf, 0xff00_ff00, 0);
    // DRAW
    push_qw(&mut buf, (0x05 << 27) | 1, 0);
    // END
    push_qw(&mut buf, 0x00, 0);
    assert!(bus.mem_write(cmd_addr as u64, &buf));

    let sum = execute_vglite_submission(&bus, cmd_addr, (buf.len() / 8) as u32).expect("exec");
    assert!(sum.ended);
    assert_eq!(sum.draws, 1);
    assert_eq!(sum.pixels_written, 8);
    let mut out = [0u8; 16];
    assert!(bus.mem_read(fb as u64, &mut out));
    for chunk in out.chunks_exact(2) {
        assert_eq!(u16::from_le_bytes([chunk[0], chunk[1]]), 0x07e0);
    }
}

#[test]
fn execute_vglite_follows_nested_call_and_return_and_multi_draw() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let main_cmd = 0x3800_0400u32;
    let sub_cmd = 0x3800_0800u32;
    let fb_a = 0x3800_2000u32;
    let fb_b = 0x3800_2100u32;
    let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
        v.extend_from_slice(&w0.to_le_bytes());
        v.extend_from_slice(&w1.to_le_bytes());
    };

    // Sub-buffer: DRAW current state, then RETURN.
    let mut sub = Vec::new();
    push_qw(&mut sub, (0x05 << 27) | 1, 0);
    push_qw(&mut sub, 0x03 << 27, 0);
    assert!(bus.mem_write(sub_cmd as u64, &sub));

    // Main buffer: set blue rect at fb_a -> CALL sub -> re-color red at fb_b -> DRAW -> END.
    let mut main = Vec::new();
    push_qw(&mut main, (0x01 << 27) | (4 << 16) | 0x0a10, fb_a);
    push_qw(&mut main, 4, (2 << 16) | 2);
    push_qw(&mut main, 0xff00_00ff, 0); // blue -> RGB565 0x001f
    push_qw(&mut main, (0x06 << 27) | 2, sub_cmd);
    push_qw(&mut main, (0x01 << 27) | (1 << 16) | 0x0a10, fb_b);
    push_qw(&mut main, (0x01 << 27) | (1 << 16) | 0x0a13, 0xffff_0000); // red -> 0xf800
    push_qw(&mut main, (0x05 << 27) | 1, 0);
    push_qw(&mut main, 0x00, 0);
    assert!(bus.mem_write(main_cmd as u64, &main));

    let sum = execute_vglite_submission(&bus, main_cmd, (main.len() / 8) as u32).expect("exec");
    assert!(sum.ended);
    assert_eq!(sum.draws, 2);
    assert_eq!(sum.pixels_written, 8);
    let mut out_a = [0u8; 8];
    let mut out_b = [0u8; 8];
    assert!(bus.mem_read(fb_a as u64, &mut out_a));
    assert!(bus.mem_read(fb_b as u64, &mut out_b));
    for c in out_a.chunks_exact(2) {
        assert_eq!(u16::from_le_bytes([c[0], c[1]]), 0x001f);
    }
    for c in out_b.chunks_exact(2) {
        assert_eq!(u16::from_le_bytes([c[0], c[1]]), 0xf800);
    }
}

#[test]
fn execute_vglite_rasterizes_fp32_triangle_path() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let cmd_addr = 0x3800_0400u32;
    let path_addr = 0x3800_0800u32;
    let fb = 0x3800_2000u32; // 8x8 RGB565 (stride 16, 128 bytes)

    // Triangle covering top-left/bottom-left/top-right corners: (0,0)-(7,0)-(0,7).
    let mut path = Vec::new();
    let push_pt = |v: &mut Vec<u8>, op: u8, x: f32, y: f32| {
        v.extend_from_slice(&(op as u32).to_le_bytes());
        v.extend_from_slice(&x.to_le_bytes());
        v.extend_from_slice(&y.to_le_bytes());
    };
    push_pt(&mut path, VLC_OP_MOVE, 0.0, 0.0);
    push_pt(&mut path, VLC_OP_LINE, 8.0, 0.0);
    push_pt(&mut path, VLC_OP_LINE, 0.0, 8.0);
    path.extend_from_slice(&(VLC_OP_CLOSE as u32).to_le_bytes());
    path.extend_from_slice(&(VLC_OP_END as u32).to_le_bytes());
    assert!(bus.mem_write(path_addr as u64, &path));

    let mut cmd = Vec::new();
    let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
        v.extend_from_slice(&w0.to_le_bytes());
        v.extend_from_slice(&w1.to_le_bytes());
    };
    // STATE 6 regs @ 0x0a10: dst, stride, (h<<16)|w, argb_color (red), path_addr, path_bytes
    push_qw(&mut cmd, (0x01 << 27) | (6 << 16) | 0x0a10, fb);
    push_qw(&mut cmd, 16, (8 << 16) | 8);
    push_qw(&mut cmd, 0xffff_0000, path_addr);
    push_qw(&mut cmd, path.len() as u32, 0);
    // DRAW + END
    push_qw(&mut cmd, (0x05 << 27) | 1, 0);
    push_qw(&mut cmd, 0x00, 0);
    assert!(bus.mem_write(cmd_addr as u64, &cmd));

    let sum = execute_vglite_submission(&bus, cmd_addr, (cmd.len() / 8) as u32).expect("exec");
    assert!(sum.ended);
    assert_eq!(sum.draws, 1);
    assert!(sum.pixels_written >= 28 && sum.pixels_written <= 36, "px={}", sum.pixels_written);

    let mut out = [0u8; 128];
    assert!(bus.mem_read(fb as u64, &mut out));
    let px = |x: usize, y: usize| -> u16 {
        let o = y * 16 + x * 2;
        u16::from_le_bytes([out[o], out[o + 1]])
    };
    assert_eq!(px(0, 0), 0xf800); // inside corner
    assert_eq!(px(2, 2), 0xf800); // inside body
    assert_eq!(px(7, 7), 0x0000); // outside triangle
    assert_eq!(px(6, 5), 0x0000); // outside triangle
}

#[test]
fn decode_and_rasterize_quad_and_cubic_bezier_path() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let fb = 0x3800_2000u32; // 16x16 RGB565 (stride 32)
    // Build a closed dome with QUAD bowing far right (control point x=18) and CUBIC returning.
    let mut path = Vec::new();
    let f = |v: &mut Vec<u8>, val: f32| v.extend_from_slice(&val.to_le_bytes());
    path.extend_from_slice(&(VLC_OP_MOVE as u32).to_le_bytes());
    f(&mut path, 0.0); f(&mut path, 0.0);
    path.extend_from_slice(&(VLC_OP_QUAD as u32).to_le_bytes());
    f(&mut path, 18.0); f(&mut path, 8.0); f(&mut path, 0.0); f(&mut path, 16.0);
    path.extend_from_slice(&(VLC_OP_CLOSE as u32).to_le_bytes());
    path.extend_from_slice(&(VLC_OP_MOVE as u32).to_le_bytes());
    f(&mut path, 0.0); f(&mut path, 0.0);
    path.extend_from_slice(&(VLC_OP_CUBIC as u32).to_le_bytes());
    f(&mut path, 2.0); f(&mut path, 0.0); f(&mut path, 2.0); f(&mut path, 4.0);
    f(&mut path, 0.0); f(&mut path, 4.0);
    path.extend_from_slice(&(VLC_OP_CLOSE as u32).to_le_bytes());
    path.extend_from_slice(&(VLC_OP_END as u32).to_le_bytes());

    let polys = decode_vglite_path_fp32(&path);
    assert_eq!(polys.len(), 2);
    assert_eq!(polys[0].len(), 9);  // 1 move + 8 quad segments
    assert_eq!(polys[1].len(), 13); // 1 move + 12 cubic segments

    // Rasterize just the QUAD dome; (x=7, y=8) must be filled (well inside apex x=9).
    let quad_end = 4 + 8 + 4 + 16 + 4;
    let mut quad_only = path[..quad_end].to_vec();
    quad_only.extend_from_slice(&(VLC_OP_END as u32).to_le_bytes());
    let px_n = exec_path_fill_rgb565(&bus, fb, 32, 16, 16, 0xff00_ff00, &quad_only);
    assert!(px_n > 80, "expected curved dome fill, got {px_n}");
    let mut out = [0u8; 512];
    assert!(bus.mem_read(fb as u64, &mut out));
    let px = |x: usize, y: usize| -> u16 {
        let o = y * 32 + x * 2;
        u16::from_le_bytes([out[o], out[o + 1]])
    };
    assert_eq!(px(7, 8), 0x07e0);  // inside bowed QUAD apex
    assert_eq!(px(15, 0), 0x0000); // outside corner
}

#[test]
fn path_fill_alpha_over_blends_semitransparent_red_over_blue() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let fb = 0x3800_2000u32;
    // Pre-fill 4x4 RGB565 background with pure blue (0x001f).
    assert_eq!(exec_solid_fill_rgb565(&bus, fb, 8, 4, 4, 0xff00_00ff), 16);
    // Overlay ~50% alpha red (0x80ff_0000).
    let wrote = exec_solid_fill_rgb565(&bus, fb, 8, 4, 4, 0x80ff_0000);
    assert_eq!(wrote, 16);
    let mut out = [0u8; 2];
    assert!(bus.mem_read(fb as u64, &mut out));
    let p = u16::from_le_bytes(out);
    let r = (p >> 11) & 0x1f;
    let g = (p >> 5) & 0x3f;
    let b = p & 0x1f;
    assert!((14..=17).contains(&r), "expected ~half red, got r={r}");
    assert_eq!(g, 0);
    assert!((14..=17).contains(&b), "expected ~half blue, got b={b}");
}

#[test]
fn affine_transform_translates_and_scales_path() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let fb = 0x3800_2000u32; // 8x8 RGB565 (stride 16)
    // Unit 2x2 square at (0,0), scaled 2x and translated by (+2, +2) -> [2..6) x [2..6).
    let mut path = Vec::new();
    let pt = |v: &mut Vec<u8>, op: u8, x: f32, y: f32| {
        v.extend_from_slice(&(op as u32).to_le_bytes());
        v.extend_from_slice(&x.to_le_bytes());
        v.extend_from_slice(&y.to_le_bytes());
    };
    pt(&mut path, VLC_OP_MOVE, 0.0, 0.0);
    pt(&mut path, VLC_OP_LINE, 2.0, 0.0);
    pt(&mut path, VLC_OP_LINE, 2.0, 2.0);
    pt(&mut path, VLC_OP_LINE, 0.0, 2.0);
    path.extend_from_slice(&(VLC_OP_CLOSE as u32).to_le_bytes());
    path.extend_from_slice(&(VLC_OP_END as u32).to_le_bytes());
    let px_n = exec_path_fill_transformed_rgb565(
        &bus, fb, 16, 8, 8, 0xffff_0000, &path,
        Some([2.0, 0.0, 2.0, 0.0, 2.0, 2.0]), false,
    );
    assert_eq!(px_n, 16);
    let mut out = [0u8; 128];
    assert!(bus.mem_read(fb as u64, &mut out));
    let px = |x: usize, y: usize| -> u16 {
        let o = y * 16 + x * 2;
        u16::from_le_bytes([out[o], out[o + 1]])
    };
    assert_eq!(px(1, 1), 0x0000);
    assert_eq!(px(2, 2), 0xf800);
    assert_eq!(px(5, 5), 0xf800);
    assert_eq!(px(6, 6), 0x0000);
}

#[test]
fn aa_path_fill_produces_intermediate_edge_coverage() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let fb = 0x3800_2000u32; // 8x8 RGB565 (stride 16)
    // Diagonal triangle whose top row crosses only ~2 of 4 vertical sub-scanlines at x=1.
    let mut path = Vec::new();
    let pt = |v: &mut Vec<u8>, op: u8, x: f32, y: f32| {
        v.extend_from_slice(&(op as u32).to_le_bytes());
        v.extend_from_slice(&x.to_le_bytes());
        v.extend_from_slice(&y.to_le_bytes());
    };
    pt(&mut path, VLC_OP_MOVE, 0.0, 0.5);
    pt(&mut path, VLC_OP_LINE, 8.0, 0.5);
    pt(&mut path, VLC_OP_LINE, 8.0, 4.0);
    pt(&mut path, VLC_OP_LINE, 0.0, 4.0);
    path.extend_from_slice(&(VLC_OP_CLOSE as u32).to_le_bytes());
    path.extend_from_slice(&(VLC_OP_END as u32).to_le_bytes());
    let px_n = exec_path_fill_transformed_rgb565(
        &bus, fb, 16, 8, 8, 0xffff_0000, &path, None, true,
    );
    assert!(px_n > 24);
    let mut out = [0u8; 128];
    assert!(bus.mem_read(fb as u64, &mut out));
    let px = |x: usize, y: usize| -> u16 {
        let o = y * 16 + x * 2;
        u16::from_le_bytes([out[o], out[o + 1]])
    };
    // Row 0 hits only 2/4 sub-scanlines (0.625, 0.875) -> ~50% red!
    let edge_r = (px(4, 0) >> 11) & 0x1f;
    let body_r = (px(4, 2) >> 11) & 0x1f;
    assert!(edge_r > 0 && edge_r < body_r, "expected partial AA edge coverage: edge_r={edge_r} body_r={body_r}");
    assert_eq!(body_r, 31);
}

#[test]
fn linear_gradient_interpolates_red_to_blue() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let fb = 0x3800_2000u32; // 8x2 RGB565 (stride 16)
    let n = exec_linear_gradient_rgb565(
        &bus, fb, 16, 8, 2, 0.5, 0.5, 7.5, 0.5, 0xffff_0000, 0xff00_00ff,
    );
    assert_eq!(n, 16);
    let mut out = [0u8; 32];
    assert!(bus.mem_read(fb as u64, &mut out));
    let px = |x: usize| u16::from_le_bytes([out[x * 2], out[x * 2 + 1]]);
    assert_eq!(px(0), 0xf800); // pure red at start
    assert_eq!(px(7), 0x001f); // pure blue at end
    let mid = px(4);
    let (mr, mb) = ((mid >> 11) & 0x1f, mid & 0x1f);
    assert!((10..=20).contains(&mr) && (12..=22).contains(&mb), "mid=0x{mid:04x}");
}

#[test]
fn blit_rgb565_and_argb8888_alpha_over() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let src = 0x3800_0800u32;
    let dst = 0x3800_2000u32; // 4x2 RGB565 (stride 8)
    // RGB565 opaque blit: write 4 green pixels to row 0.
    let green = [0xe0u8, 0x07].repeat(4);
    assert!(bus.mem_write(src as u64, &green));
    assert_eq!(
        exec_blit_rgb565(&bus, src, 8, VgSrcFormat::Rgb565, dst, 8, 0, 0, 4, 1),
        4
    );
    // ARGB8888 alpha-over blit: ~50% red over green on row 0.
    let half_red: Vec<u8> = [0x80ff_0000u32; 4]
        .into_iter()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    assert!(bus.mem_write(src as u64, &half_red));
    assert_eq!(
        exec_blit_rgb565(&bus, src, 16, VgSrcFormat::Argb8888, dst, 8, 0, 0, 4, 1),
        4
    );
    let mut out = [0u8; 2];
    assert!(bus.mem_read(dst as u64, &mut out));
    let p = u16::from_le_bytes(out);
    let (r, g, b) = ((p >> 11) & 0x1f, (p >> 5) & 0x3f, p & 0x1f);
    assert!((14..=17).contains(&r) && (29..=34).contains(&g) && b == 0, "p=0x{p:04x}");
}

#[test]
fn radial_gradient_interpolates_center_to_edge() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let fb = 0x3800_2000u32; // 9x9 RGB565 (stride 18)
    let n = exec_radial_gradient_rgb565(
        &bus, fb, 18, 9, 9, 4.5, 4.5, 4.0, 0xffff_0000, 0xff00_00ff,
    );
    assert_eq!(n, 81);
    let mut out = [0u8; 162];
    assert!(bus.mem_read(fb as u64, &mut out));
    let px = |x: usize, y: usize| -> u16 {
        let o = y * 18 + x * 2;
        u16::from_le_bytes([out[o], out[o + 1]])
    };
    assert_eq!(px(4, 4), 0xf800); // center = pure red
    assert_eq!(px(0, 0), 0x001f); // far corner = pure blue (clamped t=1.0)
    assert_eq!(px(8, 8), 0x001f);
    let mid = px(6, 4); // d=2.0 -> t=0.5
    let (mr, mb) = ((mid >> 11) & 0x1f, mid & 0x1f);
    assert!((14..=17).contains(&mr) && (14..=17).contains(&mb), "mid=0x{mid:04x}");
}

#[test]
fn execute_vglite_submission_draws_linear_and_radial_gradients() {
    let bus = SharedBus::new(vec![0u8; 4096], None).expect("shared bus");
    let cmd_addr = 0x3800_0400u32;
    let fb_lin = 0x3800_2000u32; // 8x1 RGB565
    let fb_rad = 0x3800_2100u32; // 5x5 RGB565
    let mut cmd = Vec::new();
    let push_qw = |v: &mut Vec<u8>, w0: u32, w1: u32| {
        v.extend_from_slice(&w0.to_le_bytes());
        v.extend_from_slice(&w1.to_le_bytes());
    };
    // Linear gradient: fb_lin, stride=16, 8x1, mode=1, (0.5,0.5)->(7.5,0.5), red->blue
    push_qw(&mut cmd, (0x01 << 27) | (3 << 16) | VG_STATE_DST_ADDR as u32, fb_lin);
    push_qw(&mut cmd, 16, (1 << 16) | 8);
    push_qw(&mut cmd, (0x01 << 27) | (7 << 16) | VG_STATE_GRAD_MODE as u32, 1);
    push_qw(&mut cmd, 0.5f32.to_bits(), 0.5f32.to_bits());
    push_qw(&mut cmd, 7.5f32.to_bits(), 0.5f32.to_bits());
    push_qw(&mut cmd, 0xffff_0000, 0xff00_00ff);
    push_qw(&mut cmd, (0x05 << 27) | 1, 0);
    // Radial gradient: fb_rad, stride=10, 5x5, mode=2, (2.5,2.5,r=2.0), green->red
    push_qw(&mut cmd, (0x01 << 27) | (3 << 16) | VG_STATE_DST_ADDR as u32, fb_rad);
    push_qw(&mut cmd, 10, (5 << 16) | 5);
    push_qw(&mut cmd, (0x01 << 27) | (7 << 16) | VG_STATE_GRAD_MODE as u32, 2);
    push_qw(&mut cmd, 2.5f32.to_bits(), 2.5f32.to_bits());
    push_qw(&mut cmd, 2.0f32.to_bits(), 0);
    push_qw(&mut cmd, 0xff00_ff00, 0xffff_0000);
    push_qw(&mut cmd, (0x05 << 27) | 1, 0);
    push_qw(&mut cmd, 0x00, 0);
    assert!(bus.mem_write(cmd_addr as u64, &cmd));

    let sum = execute_vglite_submission(&bus, cmd_addr, (cmd.len() / 8) as u32).expect("exec");
    assert!(sum.ended);
    assert_eq!(sum.draws, 2);
    assert_eq!(sum.pixels_written, 8 + 25);
    let mut lin = [0u8; 16];
    let mut rad = [0u8; 50];
    assert!(bus.mem_read(fb_lin as u64, &mut lin));
    assert!(bus.mem_read(fb_rad as u64, &mut rad));
    assert_eq!(u16::from_le_bytes([lin[0], lin[1]]), 0xf800);
    assert_eq!(u16::from_le_bytes([lin[14], lin[15]]), 0x001f);
    assert_eq!(u16::from_le_bytes([rad[24], rad[25]]), 0x07e0); // center (2,2) = green
    assert_eq!(u16::from_le_bytes([rad[0], rad[1]]), 0xf800);   // corner (0,0) = red
}
