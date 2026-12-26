use super::*;
use std::path::Path;

#[test]
fn inject_touch_writes_cst816t_tp_queue_entry() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    if !ota_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    let tp_q = session
        .hook_state
        .borrow()
        .profile
        .tp_queue_addr
        .expect("tp_queue_addr resolved");
    assert!(session.inject_touch(233, 400, true));
    let entry = session.uc.mem_read_as_vec(tp_q, 12).expect("read slot 0");
    assert_eq!(u16::from_le_bytes([entry[0], entry[1]]), 233);
    assert_eq!(u16::from_le_bytes([entry[2], entry[3]]), 400);
    assert_eq!(u16::from_le_bytes([entry[4], entry[5]]), 1);
    let meta = session.uc.mem_read_as_vec(tp_q + 0x54, 3).expect("read meta");
    assert_eq!(meta, vec![0, 1, 0]);
    assert!(session.inject_touch(233, 400, false));
    let up = session.uc.mem_read_as_vec(tp_q, 12).expect("read slot 0 up");
    assert_eq!(u16::from_le_bytes([up[4], up[5]]), 0);
}

#[test]
fn real_firmware_touch_taps_next_to_fitbeing_qr_screen() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    let mut tapped = false;
    for _ in 0..200_000 {
        if session.total_steps >= 165_000_000 {
            break;
        }
        session.step_n(100_000).expect("step_n ok");
        if session.stop_reason.is_some() {
            break;
        }
        if !tapped && session.logs.iter().any(|l| l.contains("view 76 layout finished")) {
            // Tap the real "Next" button (112..353, 358..445) through LVGL's own task handler.
            assert!(session.inject_touch_and_pump(233, 400, false), "clear wait_until_release");
            assert!(session.inject_touch_and_pump(233, 400, true), "inject press");
            assert!(session.inject_touch_and_pump(233, 400, false), "inject release");
            tapped = true;
            // Let the slide animation finish moving the new QR screen surface into x=0.
            let w0 = session.idle_wfi_hits;
            let mut last_p = w0;
            for _ in 0..4_000 {
                if session.idle_wfi_hits >= w0 + 600 || session.stop_reason.is_some() {
                    break;
                }
                let _ = session.step_n(200_000);
                if session.idle_wfi_hits >= last_p + 33 {
                    last_p = session.idle_wfi_hits;
                    let _ = session.pump_lvgl_task_handler();
                }
            }
            break;
        }
    }
    assert!(tapped, "expected to reach language_view (view 76) and tap Next");
    // With real view_cache multi-view compositing, tapping Next lands on OOBE Page 1
    // ("Welcome ... Fitbeing ...", dot 1 of 3) at (0,0) and preloads Page 2 (QR code, dot 2 of 3)
    // at x=+466 (0x3813_7040).
    let welcome_rgba = session
        .read_framebuffer_rgba(466, 466)
        .expect("read composited OOBE Page 1 framebuffer");
    let is_blue = |buf: &[u8], x: usize, y: usize| -> bool {
        let i = (y * 466 + x) * 4;
        buf[i + 2] > buf[i] + 30 && buf[i + 2] > 100
    };
    let is_bright = |buf: &[u8], x: usize, y: usize| -> bool {
        let i = (y * 466 + x) * 4;
        buf[i] as u32 + buf[i + 1] as u32 + buf[i + 2] as u32 > 650
    };
    let welcome_title_white = (65..115)
        .flat_map(|y| (130..340).map(move |x| (x, y)))
        .filter(|&(x, y)| is_bright(&welcome_rgba, x, y))
        .count();
    let welcome_blue = (240..285)
        .flat_map(|y| (100..235).map(move |x| (x, y)))
        .filter(|&(x, y)| is_blue(&welcome_rgba, x, y))
        .count();
    assert!(welcome_title_white > 1_000, "expected 'Welcome' title on Page 1, got {welcome_title_white}");
    assert!(welcome_blue > 200, "expected blue 'Fitbeing' on Page 1, got {welcome_blue}");
    // Page 2 (Fitbeing QR code) is preloaded at x=+466 in the tracked offscreen surface.
    let qr_data = session
        .mmio
        .borrow()
        .view_surfaces
        .iter()
        .find_map(|&(surf, data)| {
            let mut e = [0u8; 0x20];
            session.uc.mem_read(surf - 0x40, &mut e).ok()?;
            let x1 = i16::from_le_bytes([e[0x18], e[0x19]]);
            (x1 == 466).then_some(data)
        })
        .expect("expected preloaded QR surface at x=+466");
    let qr_raw = session
        .uc
        .mem_read_as_vec(qr_data, 466 * 466 * 2)
        .expect("read QR PSRAM buffer");
    let rgba = crate::cpu::display::decode_rgb565_to_rgba(&qr_raw, 466, 466);
    let px_lum = |x: usize, y: usize| -> u32 {
        let i = (y * 466 + x) * 4;
        rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32
    };
    // Real Fitbeing QR code (I1 1-bit row-padded, 185x185 centered ~x=140..325, y=68..253).
    let qr_white = (80..240)
        .flat_map(|y| (150..315).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) > 650)
        .count();
    let qr_black = (80..240)
        .flat_map(|y| (150..315).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) < 30)
        .count();
    assert!(qr_white > 5_000 && qr_black > 5_000, "expected real QR code, got white={qr_white} black={qr_black}");
    // Highlighted blue "Fitbeing" text (A2 continuous 2-bit font) at ~x=240..360, y=280..320.
    let fitbeing_blue = (280..320)
        .flat_map(|y| (240..360).map(move |x| (x, y)))
        .filter(|&(x, y)| is_blue(&rgba, x, y))
        .count();
    assert!(fitbeing_blue > 200, "expected blue 'Fitbeing' A2 text pixels, got {fitbeing_blue}");
}

#[test]
fn real_firmware_swipe_advances_oobe_page1_to_qr_page2() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    let run_ms = |s: &mut EmulatorSession, ms: usize| {
        let start_wfi = s.idle_wfi_hits;
        let mut last_pump = start_wfi;
        let mut iters = 0usize;
        while s.idle_wfi_hits < start_wfi + ms && iters < ms * 10 + 500 {
            iters += 1;
            let _ = s.step_n(200_000);
            if s.stop_reason.is_some() {
                break;
            }
            if s.idle_wfi_hits >= last_pump + 16 {
                last_pump = s.idle_wfi_hits;
                let _ = s.tick_ui_vsync();
                let _ = s.pump_lvgl_task_handler();
            }
        }
    };

    let mut tapped = false;
    for _ in 0..200_000 {
        if session.total_steps >= 165_000_000 {
            break;
        }
        session.step_n(100_000).expect("step_n ok");
        if session.stop_reason.is_some() {
            break;
        }
        if !tapped && session.logs.iter().any(|l| l.contains("view 76 layout finished")) {
            assert!(session.inject_touch_and_pump(233, 400, false));
            assert!(session.inject_touch_and_pump(233, 400, true));
            assert!(session.inject_touch_and_pump(233, 400, false));
            tapped = true;
            run_ms(&mut session, 600);
            break;
        }
    }
    assert!(tapped, "expected to reach language_view (view 76) and tap Next");
    let sig_before = session.view_surface_signature();

    // Swipe left across OOBE Page 1 (bind_welcome_view -> appguide_view QR code)
    // through the emulator's public inject_touch_and_pump API (> 155 px threshold).
    assert!(session.inject_touch_and_pump(380, 233, false));
    assert!(session.inject_touch_and_pump(380, 233, true));
    for x in (80u16..=350).rev().step_by(30) {
        run_ms(&mut session, 16);
        assert!(session.inject_touch_and_pump(x, 233, true));
    }
    run_ms(&mut session, 16);
    assert!(session.inject_touch_and_pump(80, 233, false));
    run_ms(&mut session, 650);

    let sig_after = session.view_surface_signature();
    assert_ne!(sig_before, sig_after, "expected view_surface_signature to update after swipe");

    let qr_surf_x1 = session
        .mmio
        .borrow()
        .view_surfaces
        .iter()
        .find_map(|&(surf, data)| {
            if data != 0x3813_7040 {
                return None;
            }
            let mut e = [0u8; 0x20];
            session.uc.mem_read(surf - 0x40, &mut e).ok()?;
            Some(i16::from_le_bytes([e[0x18], e[0x19]]))
        })
        .expect("expected tracked QR surface (0x3813_7040)");
    assert_eq!(qr_surf_x1, 0, "expected QR surface (Page 2) to slide to x=0, got {qr_surf_x1}");

    let rgba = session
        .read_framebuffer_rgba(466, 466)
        .expect("read composited framebuffer after swipe");
    let px_lum = |x: usize, y: usize| -> u32 {
        let i = (y * 466 + x) * 4;
        rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32
    };
    let is_blue = |x: usize, y: usize| -> bool {
        let i = (y * 466 + x) * 4;
        rgba[i + 2] > rgba[i] + 30 && rgba[i + 2] > 100
    };
    let qr_white = (80..240)
        .flat_map(|y| (150..315).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) > 650)
        .count();
    let qr_black = (80..240)
        .flat_map(|y| (150..315).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) < 30)
        .count();
    let fitbeing_blue = (280..320)
        .flat_map(|y| (240..360).map(move |x| (x, y)))
        .filter(|&(x, y)| is_blue(x, y))
        .count();
    assert!(
        qr_white > 5_000 && qr_black > 5_000 && fitbeing_blue > 200,
        "expected swipe to advance OOBE Page 1 -> Page 2 (QR), got white={qr_white} black={qr_black} blue={fitbeing_blue}"
    );
}

#[test]
fn real_firmware_simulate_pair_advances_oobe_to_bind_result() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    let run_ms = |s: &mut EmulatorSession, ms: usize| {
        let start_wfi = s.idle_wfi_hits;
        let mut last_pump = start_wfi;
        let mut iters = 0usize;
        while s.idle_wfi_hits < start_wfi + ms && iters < ms * 10 + 500 {
            iters += 1;
            let _ = s.step_n(200_000);
            if s.stop_reason.is_some() {
                break;
            }
            if s.idle_wfi_hits >= last_pump + 16 {
                last_pump = s.idle_wfi_hits;
                let _ = s.tick_ui_vsync();
                let _ = s.pump_lvgl_task_handler();
            }
        }
    };
    let mut tapped = false;
    for _ in 0..200_000 {
        if session.total_steps >= 165_000_000 {
            break;
        }
        session.step_n(100_000).expect("step_n ok");
        if session.stop_reason.is_some() {
            break;
        }
        if !tapped && session.logs.iter().any(|l| l.contains("view 76 layout finished")) {
            assert!(session.inject_touch_and_pump(233, 400, false));
            assert!(session.inject_touch_and_pump(233, 400, true));
            assert!(session.inject_touch_and_pump(233, 400, false));
            tapped = true;
            run_ms(&mut session, 600);
            break;
        }
    }
    assert!(tapped, "expected to reach view 76 and tap Next");
    // Swipe Page 1 -> Page 2 (appguide_view) -> Page 3 (qrcode_view).
    for _ in 0..2 {
        assert!(session.inject_touch_and_pump(380, 233, false));
        assert!(session.inject_touch_and_pump(380, 233, true));
        for x in (80u16..=350).rev().step_by(30) {
            run_ms(&mut session, 16);
            assert!(session.inject_touch_and_pump(x, 233, true));
        }
        run_ms(&mut session, 16);
        assert!(session.inject_touch_and_pump(80, 233, false));
        run_ms(&mut session, 650);
    }

    assert!(session.simulate_pair(), "simulate_pair should succeed");
    let log_mark = session.logs.len();
    run_ms(&mut session, 1_500);
    let after = session
        .read_framebuffer_rgba(466, 466)
        .expect("read framebuffer after simulate_pair");
    let is_green = |x: usize, y: usize| -> bool {
        let i = (y * 466 + x) * 4;
        after[i + 1] > after[i] + 40 && after[i + 1] > after[i + 2] + 40 && after[i + 1] > 120
    };
    let is_bright = |x: usize, y: usize| -> bool {
        let i = (y * 466 + x) * 4;
        after[i] as u32 + after[i + 1] as u32 + after[i + 2] as u32 > 650
    };
    let check_green = (120..280)
        .flat_map(|y| (160..306).map(move |x| (x, y)))
        .filter(|&(x, y)| is_green(x, y))
        .count();
    let well_done_white = (300..355)
        .flat_map(|y| (140..326).map(move |x| (x, y)))
        .filter(|&(x, y)| is_bright(x, y))
        .count();
    assert!(session.stop_reason.is_none(), "unexpected stop: {:?}", session.stop_reason);
    assert!(
        check_green > 800,
        "expected green checkmark on bind_result_view, got {check_green}"
    );
    assert!(
        well_done_white > 800,
        "expected 'Well Done' text on bind_result_view, got {well_done_white}"
    );
    // Transition from "Well Done" into the real launcher (view 55/51/59) without Zephyr assert!
    assert!(session.finish_pair(), "finish_pair should succeed");
    run_ms(&mut session, 1_500);
    let assert_hits = session.logs[log_mark..]
        .iter()
        .filter(|l| l.contains("invalid priority (15)"))
        .count();
    assert_eq!(assert_hits, 0, "expected zero idle-thread priority 15 asserts");
    let launched = session
        .mmio
        .borrow()
        .view_surfaces
        .iter()
        .any(|&(surf, _)| {
            let mut e = [0u8; 0x20];
            if surf < 0x40 || session.uc.mem_read(surf - 0x40, &mut e).is_err() {
                return false;
            }
            let ep = u32::from_le_bytes([e[0x14], e[0x15], e[0x16], e[0x17]]);
            (0x1000_0000..0x1020_0000).contains(&ep)
        });
    assert!(launched, "expected launcher view_cache surfaces after finish_pair");
    let home_rgba = session
        .read_framebuffer_rgba(466, 466)
        .expect("read framebuffer after finish_pair");
    let pip_green = home_rgba
        .chunks_exact(4)
        .filter(|p| p[1] > p[0].saturating_add(30) && p[1] > p[2].saturating_add(30) && p[1] > 80)
        .count();
    assert!(pip_green > 15_000, "expected Pip-Boy watchface view 59 after finish_pair, got {pip_green} green px");
}

#[test]
fn real_firmware_drag_scrolls_language_roller_to_portugues() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    let mut reached = false;
    for _ in 0..200_000 {
        if session.total_steps >= 165_000_000 {
            break;
        }
        session.step_n(100_000).expect("step_n ok");
        if session.logs.iter().any(|l| l.contains("view 76 layout finished")) {
            reached = true;
            break;
        }
    }
    assert!(reached, "expected to reach language_view (view 76)");

    let run_ms = |s: &mut EmulatorSession, ms: usize| {
        let start_wfi = s.idle_wfi_hits;
        let mut last_pump = start_wfi;
        let mut iters = 0usize;
        while s.idle_wfi_hits < start_wfi + ms && iters < ms * 10 + 500 {
            iters += 1;
            let _ = s.step_n(200_000);
            if s.stop_reason.is_some() {
                break;
            }
            if s.idle_wfi_hits >= last_pump + 33 {
                last_pump = s.idle_wfi_hits;
                let _ = s.pump_lvgl_task_handler();
            }
        }
    };

    let (_, seq_before) = session.fb_info();
    let before = session
        .read_framebuffer_rgba(466, 466)
        .expect("read view 76 before drag");
    // Drag the real LVGL language roller upward from (233, 280) to (233, 120).
    assert!(session.inject_touch_and_pump(233, 280, false));
    assert!(session.inject_touch_and_pump(233, 280, true));
    for y in (120u16..=260).rev().step_by(20) {
        run_ms(&mut session, 30);
        assert!(session.inject_touch_and_pump(233, y, true));
    }
    run_ms(&mut session, 30);
    assert!(session.inject_touch_and_pump(233, 120, false));
    run_ms(&mut session, 500);

    let (_, seq_after) = session.fb_info();
    assert!(
        seq_after > seq_before,
        "expected SDMA2 2D strided partial redraws to bump psram_fb_seq ({seq_before} -> {seq_after})"
    );
    let after = session
        .read_framebuffer_rgba(466, 466)
        .expect("read view 76 after drag");
    let region_diff = |x0: usize, x1: usize, y0: usize, y1: usize| -> usize {
        (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let i = (y * 466 + x) * 4;
                before[i..i + 4] != after[i..i + 4]
            })
            .count()
    };
    // Header localized ("Language" -> "Idioma"), roller scrolled ("English" -> "Português"),
    // and button localized ("Next" -> "Próximo").
    assert!(region_diff(180, 320, 40, 85) > 200, "expected header localization diff");
    assert!(region_diff(120, 346, 140, 320) > 2_000, "expected roller scroll diff");
    assert!(region_diff(150, 316, 370, 430) > 200, "expected button localization diff");
}

