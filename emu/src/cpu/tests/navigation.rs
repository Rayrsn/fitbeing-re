use super::*;
use std::path::Path;

#[test]
fn real_firmware_de_fill_renders_notification_cards_without_tearing() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    s.set_skip_oobe(true);
    for _ in 0..2_000 {
        if s.fb_info().1 >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        s.step_n(250_000).expect("step");
    }
    let run_ms = |s: &mut EmulatorSession, ms: usize| {
        let start = s.idle_wfi_hits;
        let mut last = start;
        for _ in 0..(ms * 10 + 500) {
            if s.idle_wfi_hits >= start + ms || s.stop_reason.is_some() {
                break;
            }
            let _ = s.step_n(200_000);
            if s.idle_wfi_hits >= last + 16 {
                last = s.idle_wfi_hits;
                let _ = s.tick_ui_vsync();
                let _ = s.pump_lvgl_task_handler();
            }
        }
    };
    run_ms(&mut s, 600);
    // Open notification shade (view 67).
    s.inject_touch_and_pump(233, 15, false);
    s.inject_touch_and_pump(233, 15, true);
    for y in (40u16..=400).step_by(40) {
        run_ms(&mut s, 20);
        s.inject_touch_and_pump(233, y, true);
    }
    s.inject_touch_and_pump(233, 400, false);
    run_ms(&mut s, 500);
    assert_eq!(s.topmost_view_id(), Some(67), "expected view 67 notifications topmost");
    assert!(!s.tick_watchface(1000), "tick_watchface must skip on notifications view 67");

    // Drag notification list down and back up (triggers 429px/439px DE PATH_FILL 0x4006_c400).
    s.inject_touch_and_pump(233, 180, false);
    s.inject_touch_and_pump(233, 180, true);
    for step in 0..8u16 {
        run_ms(&mut s, 20);
        s.inject_touch_and_pump(233, 180 + step * 18, true);
    }
    for step in 0..10u16 {
        run_ms(&mut s, 20);
        s.inject_touch_and_pump(233, 324u16.saturating_sub(step * 18), true);
    }
    let rgba = s.read_framebuffer_rgba(466, 466).expect("notif fb");
    // Verify the central card area contains solid #181818-ish card body pixels (filled via 0x4006_c400),
    // rather than black bands or torn diagonal streaks.
    let card_gray = (180..290)
        .flat_map(|y| (80..360).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = (y * 466 + x) * 4;
            let (r, g, b) = (rgba[i], rgba[i + 1], rgba[i + 2]);
            (14..40).contains(&r) && (14..40).contains(&g) && (14..40).contains(&b)
        })
        .count();
    assert!(
        card_gray > 12_000,
        "expected solid filled notification card body (0x4006_c400), got {card_gray} px"
    );
    // Verify the left gutter outside the card stays cleanly cleared black (no 429/439px bleed).
    let gutter_nonblack = (180..290)
        .flat_map(|y| (4..20).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = (y * 466 + x) * 4;
            rgba[i] > 16 || rgba[i + 1] > 16 || rgba[i + 2] > 16
        })
        .count();
    assert_eq!(
        gutter_nonblack, 0,
        "expected cleanly cleared left gutter outside notification card, got {gutter_nonblack} stale px"
    );
    // Release drag, settle, and tap the WhatsApp card to open message_info_view (Image 1 fix).
    s.inject_touch_and_pump(233, 144, false);
    run_ms(&mut s, 300);
    s.inject_touch_and_pump(233, 140, false);
    s.inject_touch_and_pump(233, 140, true);
    run_ms(&mut s, 30);
    s.inject_touch_and_pump(233, 140, false);
    run_ms(&mut s, 400);
    let detail = s.read_framebuffer_rgba(466, 466).expect("detail fb");
    let detail_band_gray = (150..290)
        .flat_map(|y| (100..360).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = (y * 466 + x) * 4;
            let (r, g, b) = (detail[i], detail[i + 1], detail[i + 2]);
            (14..40).contains(&r) && (14..40).contains(&g) && (14..40).contains(&b)
        })
        .count();
    assert!(
        detail_band_gray > 20_000,
        "expected filled detail card middle band (y=150..290), got {detail_band_gray} px"
    );
}

#[test]
fn real_firmware_crown_scrolls_apps_waterfall_and_sport_list() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    s.set_skip_oobe(true);
    for _ in 0..2_000 {
        if s.fb_info().1 >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        s.step_n(250_000).expect("step");
    }
    let run_ms = |s: &mut EmulatorSession, ms: usize| {
        let start = s.idle_wfi_hits;
        let mut last = start;
        for _ in 0..(ms * 10 + 500) {
            if s.idle_wfi_hits >= start + ms || s.stop_reason.is_some() {
                break;
            }
            let _ = s.step_n(200_000);
            if s.idle_wfi_hits >= last + 16 {
                last = s.idle_wfi_hits;
                let _ = s.tick_ui_vsync();
                let _ = s.pump_lvgl_task_handler();
            }
        }
    };
    let px_diff = |a: &[u8], b: &[u8]| -> usize {
        a.chunks_exact(4)
            .zip(b.chunks_exact(4))
            .filter(|(p, q)| {
                (p[0] as i32 - q[0] as i32).abs()
                    + (p[1] as i32 - q[1] as i32).abs()
                    + (p[2] as i32 - q[2] as i32).abs()
                    > 30
            })
            .count()
    };
    run_ms(&mut s, 600);
    // 1. Crown scroll inside apps_waterfall_view (0xd0).
    assert!(s.press_crown_button(true), "open apps_waterfall_view");
    run_ms(&mut s, 800);
    let app_before = s.read_framebuffer_rgba(466, 466).expect("app list before");
    for _ in 0..3 {
        assert!(s.inject_crown_and_pump(12, true));
        run_ms(&mut s, 100);
    }
    let app_after = s.read_framebuffer_rgba(466, 466).expect("app list after");
    let app_diff = px_diff(&app_before, &app_after);
    assert!(
        app_diff > 10_000,
        "expected crown scroll to move apps_waterfall_view, got {app_diff} changed px"
    );
    // Verify ROM 0x0000_70cc (sw_transform_area_get_bound) preserves scaled squircle icons.
    let app_green = app_after
        .chunks_exact(4)
        .filter(|p| p[1] > 140 && p[0] < 120 && p[2] < 120)
        .count();
    assert!(
        app_green > 8_000,
        "expected scaled squircle icons to remain rendered after scrolling apps_view, got {app_green} green px"
    );
    // Verify tick_watchface() skips cleanly when a non-59 view is topmost.
    assert_eq!(s.topmost_view_id(), Some(134));
    assert!(!s.tick_watchface(1000), "tick_watchface must skip on apps_view");
    // 2. Crown scroll inside sport_list_view (0x58).
    assert!(s.press_side_button(), "open sport_list_view");
    run_ms(&mut s, 800);
    assert_eq!(s.topmost_view_id(), Some(88));
    assert!(!s.tick_watchface(1000), "tick_watchface must skip on sport_list_view");
    let sport_before = s.read_framebuffer_rgba(466, 466).expect("sport list before");
    for _ in 0..3 {
        assert!(s.inject_crown_and_pump(12, true));
        run_ms(&mut s, 100);
    }
    let sport_after = s.read_framebuffer_rgba(466, 466).expect("sport list after");
    let sport_diff = px_diff(&sport_before, &sport_after);
    assert!(
        sport_diff > 10_000,
        "expected crown scroll to move sport_list_view, got {sport_diff} changed px"
    );
    // 3. Zero false-positive gui_malloc/gui_free thread warnings during call_thumb_fn.
    let gui_warns = s
        .logs
        .iter()
        .filter(|l| l.contains("called in thread 0x380cfa38"))
        .count();
    assert_eq!(gui_warns, 0, "expected zero gui_thread_check warnings during call_thumb_fn");
}

#[test]
fn real_firmware_crown_opens_apps_waterfall_view() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    s.set_skip_oobe(true);
    for _ in 0..2_000 {
        if s.fb_info().1 >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        s.step_n(250_000).expect("step");
    }
    let w0 = s.idle_wfi_hits;
    for _ in 0..3_500 {
        if s.idle_wfi_hits >= w0 + 300 || s.stop_reason.is_some() {
            break;
        }
        let _ = s.step_n(200_000);
    }
    assert!(s.press_crown_button(true), "open_app_list (0x100d_2100) should succeed");
    let w1 = s.idle_wfi_hits;
    let mut last = w1;
    for _ in 0..4_000 {
        if s.idle_wfi_hits >= w1 + 600 || s.stop_reason.is_some() {
            break;
        }
        let _ = s.step_n(200_000);
        if s.idle_wfi_hits >= last + 16 {
            last = s.idle_wfi_hits;
            let _ = s.tick_ui_vsync();
            let _ = s.pump_lvgl_task_handler();
        }
    }
    assert!(s.stop_reason.is_none(), "unexpected stop: {:?}", s.stop_reason);
    let rgba = s.read_framebuffer_rgba(466, 466).expect("applist fb");
    // Verify white app-list labels ("Activity", "Workout", "Workout Records") next to icons.
    let labels_white = (60..420)
        .flat_map(|y| (170..380).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = (y * 466 + x) * 4;
            rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32 > 600
        })
        .count();
    assert!(
        labels_white > 3_000,
        "expected real apps_waterfall_view labels, got {labels_white}"
    );
}

#[test]
fn real_firmware_sport_list_renders_workout_labels() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    s.set_skip_oobe(true);
    for _ in 0..2_000 {
        if s.fb_info().1 >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        s.step_n(250_000).expect("step");
    }
    let w0 = s.idle_wfi_hits;
    for _ in 0..3_500 {
        if s.idle_wfi_hits >= w0 + 300 || s.stop_reason.is_some() {
            break;
        }
        let _ = s.step_n(200_000);
    }
    assert!(s.press_side_button());
    let w1 = s.idle_wfi_hits;
    let mut last = w1;
    for _ in 0..4_000 {
        if s.idle_wfi_hits >= w1 + 500 || s.stop_reason.is_some() {
            break;
        }
        let _ = s.step_n(200_000);
        if s.idle_wfi_hits >= last + 16 {
            last = s.idle_wfi_hits;
            let _ = s.tick_ui_vsync();
            let _ = s.pump_lvgl_task_handler();
        }
    }
    let rgba = s.read_framebuffer_rgba(466, 466).expect("fb");
    // Workout row labels ("Outdoor Running", "Outdoor Walking", "Trail Running") inside capsules.
    let text_white = (100..400)
        .flat_map(|y| (150..360).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = (y * 466 + x) * 4;
            rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32 > 600
        })
        .count();
    assert!(
        text_white > 2_000,
        "expected white workout row labels via snprintf/cbvprintf, got {text_white}"
    );
}

#[test]
fn real_firmware_gpiob_pin31_irq_reads_cst816t_over_i2c0_into_tp_queue() {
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
    for _ in 0..20 {
        let _ = session.step_n(200_000);
    }
    let tp_q = session
        .hook_state
        .borrow()
        .profile
        .tp_queue_addr
        .expect("tp_queue_addr resolved");
    // Pure hardware GPIOB pin 31 press IRQ -> gpio_acts_isr -> CST816T ISR -> real I2C_0 read -> tp_queue
    session.trigger_touch_irq(233, 405, true);
    for _ in 0..30 {
        let _ = session.step_n(200_000);
    }
    let slot1 = session.uc.mem_read_as_vec(tp_q + 12, 6).expect("read tp slot 1");
    assert_eq!(u16::from_le_bytes([slot1[0], slot1[1]]), 233);
    assert_eq!(u16::from_le_bytes([slot1[2], slot1[3]]), 405);
    assert_eq!(u16::from_le_bytes([slot1[4], slot1[5]]), 1);
    // Pure hardware GPIOB pin 31 release IRQ
    session.trigger_touch_irq(233, 405, false);
    for _ in 0..30 {
        let _ = session.step_n(200_000);
    }
    let slot0 = session.uc.mem_read_as_vec(tp_q, 6).expect("read tp slot 0");
    assert_eq!(u16::from_le_bytes([slot0[0], slot0[1]]), 233);
    assert_eq!(u16::from_le_bytes([slot0[2], slot0[3]]), 405);
    assert_eq!(u16::from_le_bytes([slot0[4], slot0[5]]), 0);
    let pd = session.mmio.borrow().regs.get(&0x4006_8244).copied().unwrap_or(0);
    assert_eq!(pd & (1 << 31), 0, "expected gpio_acts_isr to W1C GPIOB pin 31 IRQ_PD");
}

#[test]
fn real_firmware_consumes_crown_encoder_event() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    let rb = session
        .hook_state
        .borrow()
        .profile
        .lv_crown_rb_addr
        .expect("lv_crown_rb_addr resolved");
    for _ in 0..200_000 {
        if session.total_steps >= 165_000_000 {
            break;
        }
        session.step_n(100_000).expect("step_n ok");
        if session.logs.iter().any(|l| l.contains("view 76 layout finished")) {
            let mut hdr = [0u8; 8];
            session.uc.mem_read(rb, &mut hdr).expect("read hdr before");
            let head_before = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
            let tail_before = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
            assert!(session.inject_crown_and_pump(1, false), "inject crown scroll");
            session.uc.mem_read(rb, &mut hdr).expect("read hdr after");
            let head_after = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
            let tail_after = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
            assert_eq!(head_after, head_before.wrapping_add(1), "head should increment");
            assert!(tail_after > tail_before, "expected firmware lvgl_encoder_read_cb to consume crown event (tail {tail_before} -> {tail_after})");
            return;
        }
    }
    panic!("did not reach view 76");
}

#[test]
fn real_firmware_compositor_keeps_active_watchface_over_preloads() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    s.set_skip_oobe(true);
    for _ in 0..2_000 {
        if s.fb_info().1 >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        s.step_n(250_000).expect("step");
    }
    // Let view_cache preload both neighbor views (Activity @ +466, Suggestions @ -466).
    let w0 = s.idle_wfi_hits;
    let mut iters = 0usize;
    while s.idle_wfi_hits < w0 + 300 && iters < 3_500 {
        iters += 1;
        let _ = s.step_n(200_000);
        if s.stop_reason.is_some() {
            break;
        }
    }
    let tracked = s.mmio.borrow().view_surfaces.clone();
    assert!(
        tracked.len() >= 3,
        "expected view 59 + preloaded neighbor surfaces, got {tracked:?}"
    );
    // Even after psram_fb_addr moved to the offscreen preload buffer (0x3820_b1c0),
    // read_framebuffer_rgba must still composite the active watchface at (0, 0).
    let composited = s
        .read_framebuffer_rgba(466, 466)
        .expect("read composited framebuffer");
    let dial_raw = s
        .uc
        .mem_read_as_vec(0x3813_7040, 466 * 466 * 2)
        .expect("read view 59 buffer");
    let dial_rgba = crate::cpu::display::decode_rgb565_to_rgba(&dial_raw, 466, 466);
    assert_eq!(
        composited, dial_rgba,
        "expected active compositor output to match focused view 59 (0x3813_7040), not offscreen preload"
    );
}

#[test]
fn real_firmware_carousel_switches_to_activity_view_55() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    s.set_skip_oobe(true);
    // Pin RTC to the date with recorded activity data in captures/part_42_user.bin (Dec 22, 2026)
    // so the test is deterministic regardless of the host wall clock date.
    s.mmio.borrow_mut().rtc_override = Some(
        chrono::NaiveDate::from_ymd_opt(2026, 12, 22)
            .and_then(|d| d.and_hms_opt(18, 20, 0))
            .unwrap(),
    );
    for _ in 0..2_000 {
        if s.fb_info().1 >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        s.step_n(250_000).expect("step");
    }
    let w0 = s.idle_wfi_hits;
    while s.idle_wfi_hits < w0 + 300 && s.stop_reason.is_none() {
        let _ = s.step_n(200_000);
    }
    let (idx, ids) = s.carousel_state().expect("live view_cache carousel state");
    assert!(ids.contains(&59) && ids.contains(&55), "expected views 59 and 55 in {ids:?}");
    assert_eq!(ids[idx], 59, "expected watchface view 59 focused initially, got {ids:?} idx={idx}");

    let before = s.read_framebuffer_rgba(466, 466).expect("read view 59");
    let target = s.cycle_carousel_view(1).expect("cycle carousel right to Activity");
    assert_eq!(target, 55, "expected view 55 (Daily Activity) after view 59");
    // Verify DE_CTL1 bit 0 Q12 bilinear scaling on view 51 ("Suggestions" / "Recently" icons):
    // the middle Camera icon (x=181..285, y=226..310) must be rounded at the bottom (corners dark)
    // and lit near bottom-center instead of flat-clipped.
    let v51_raw = s.uc.mem_read_as_vec(0x3820_b1c0, 466 * 466 * 2).expect("read view 51 buffer");
    let v51_rgba = crate::cpu::display::decode_rgb565_to_rgba(&v51_raw, 466, 466);
    let lum = |x: usize, y: usize| -> u32 {
        let i = (y * 466 + x) * 4;
        v51_rgba[i] as u32 + v51_rgba[i + 1] as u32 + v51_rgba[i + 2] as u32
    };
    let cam_bot_mid = lum(233, 305);
    let cam_bot_corner = lum(182, 307);
    assert!(
        cam_bot_mid > 250 && cam_bot_corner < 120,
        "expected scaled rounded Camera icon on view 51, got mid={cam_bot_mid} corner={cam_bot_corner}"
    );
    let after = s.read_framebuffer_rgba(466, 466).expect("read view 55");
    let diff_px = before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(diff_px > 100_000, "expected full screen switch to view 55, got diff_px={diff_px}");
    // Verify the real green steps arc on the upper-left bezel of Daily Activity (view 55).
    let green_arc = (65..140)
        .flat_map(|y| (20..95).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let i = (y * 466 + x) * 4;
            after[i + 1] > 180 && after[i] < 80
        })
        .count();
    assert!(green_arc > 300, "expected green steps arc pixels on view 55, got {green_arc}");
    // Multi-hop carousel verification: 55 -> 51 (Suggestions) -> 59 (watchface) with zero overflow.
    let prev = s.cycle_carousel_view(-2).expect("cycle back to view 51");
    assert_eq!(prev, 51, "expected view 51 (Suggestions)");
    let back = s.cycle_carousel_view(1).expect("cycle back to view 59");
    assert_eq!(back, 59, "expected view 59 (watchface)");
    let back_rgba = s.read_framebuffer_rgba(466, 466).expect("read view 59 after round-trip");
    let back_diff_55 = after
        .chunks_exact(4)
        .zip(back_rgba.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(back_diff_55 > 100_000, "expected view 59 back at (0,0), got diff_vs_55={back_diff_55}");
}

#[test]
fn real_firmware_ticks_watchface_second_hand_live() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    s.set_skip_oobe(true);
    let t0 = chrono::NaiveDate::from_ymd_opt(2026, 12, 22)
        .and_then(|d| d.and_hms_opt(10, 10, 0))
        .unwrap();
    let t1 = chrono::NaiveDate::from_ymd_opt(2026, 12, 22)
        .and_then(|d| d.and_hms_opt(10, 10, 15))
        .unwrap();
    s.mmio.borrow_mut().rtc_override = Some(t0);
    for _ in 0..2_000 {
        if s.fb_info().1 >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        s.step_n(250_000).expect("step");
    }
    let w0 = s.idle_wfi_hits;
    while s.idle_wfi_hits < w0 + 150 && s.stop_reason.is_none() {
        let _ = s.step_n(200_000);
    }
    assert!(
        s.mmio.borrow().plate_dial_ctx.is_some(),
        "expected plate_dial_ctx to be captured during view 59 load"
    );
    let before = s.read_framebuffer_rgba(466, 466).expect("read view 59 at 10:10:00");
    // Advance RTC by +15s and trigger the firmware's own plate_dial_tick(ctx, 1000).
    s.mmio.borrow_mut().rtc_override = Some(t1);
    assert!(s.tick_watchface(1_000), "tick_watchface should succeed");
    let after = s.read_framebuffer_rgba(466, 466).expect("read view 59 at 10:10:15");
    let diff_px = before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        diff_px > 500,
        "expected live second-hand redraw after plate_dial_tick(+15s), got diff_px={diff_px}"
    );
}

#[test]
fn real_firmware_crown_and_tick_mid_preload_do_not_oom_or_fault() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    if !ota_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load ota");
    let mut s = EmulatorSession::new(ota).expect("session");
    s.set_skip_oobe(true);
    for _ in 0..2_000 {
        let (_, fb) = s.fb_info();
        if fb >= 8 || s.total_steps >= 200_000_000 {
            break;
        }
        let _ = s.step_n(250_000);
    }
    // Hammer step_n(60_000) + tick_watchface + crown clicks while view_cache is mid-preload.
    for i in 0..80 {
        let _ = s.step_n(60_000);
        assert!(s.stop_reason.is_none(), "faulted at iter {i}: {:?}", s.stop_reason);
        if i % 3 == 0 {
            let _ = s.tick_watchface(1_000);
        }
        if i >= 20 {
            let _ = s.inject_crown_and_pump(0, true);
            let _ = s.inject_crown_and_pump(0, false);
        }
        assert!(
            !s.logs.iter().any(|l| l.contains("lv_mem_buf_get")),
            "LVGL lv_mem_buf_get OOM at iter {i} (step {})",
            s.total_steps
        );
        assert!(s.stop_reason.is_none(), "faulted after pump at iter {i}: {:?}", s.stop_reason);
    }
}

