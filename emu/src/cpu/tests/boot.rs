use super::*;
use std::path::Path;

#[test]
fn step_n_boots_cleanly_past_20m_equivalent_bursts() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let ota = OtaImage::from_file(ota_path).expect("load v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    assert!(session.boot_ok, "expected boot_ok == true");

    for burst in 0..850 {
        session.step_n(25_000).expect("step_n ok");
        if session.stop_reason.is_some() {
            panic!(
                "Emulator faulted at burst {burst}, step {}, pc=0x{:08x}, reason={:?}",
                session.total_steps, session.pc, session.stop_reason
            );
        }
    }

    assert_eq!(
        session.boot_stage,
        BootStage::DisplayReady,
        "expected DisplayReady ([GPU] power on), got {:?} after {} steps",
        session.boot_stage,
        session.total_steps
    );
    assert!(session.stop_reason.is_none());
    assert!(session.idle_wfi_hits > 0, "expected calm WFI idle ticks after DisplayReady");
}

#[test]
fn step_n_survives_long_idle_past_5m_steps() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let ota = OtaImage::from_file(ota_path).expect("load v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    assert!(session.boot_ok);

    let mut bursts = 0usize;
    while session.total_steps < 6_000_000 && bursts < 50_000 {
        session.step_n(25_000).expect("step_n ok");
        bursts += 1;
        if session.stop_reason.is_some() {
            panic!(
                "Emulator faulted at burst {bursts}, step {}, pc=0x{:08x}, reason={:?}",
                session.total_steps, session.pc, session.stop_reason
            );
        }
    }

    assert!(
        session.total_steps >= 6_000_000,
        "expected >= 6M steps, got {} after {bursts} bursts",
        session.total_steps
    );
    assert_eq!(session.boot_stage, BootStage::DisplayReady);
    assert!(session.stop_reason.is_none());
}

#[test]
fn real_firmware_renders_zeblaze_welcome_logo_via_rom_lz4_and_de() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        eprintln!("skipping real welcome logo test: OTA or NOR dump not present");
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    // Stop right after the 4 initial welcome-logo SDMA2 bands complete (before launcher overwrites them).
    for _ in 0..250 {
        session.step_n(25_000).expect("step_n ok");
        if session.stop_reason.is_some() {
            panic!("faulted at step {}: {:?}", session.total_steps, session.stop_reason);
        }
        if session.mmio.borrow().psram_fb_seq >= 4 {
            break;
        }
    }
    assert!(
        session.mmio.borrow().fb_frame_count >= 4,
        "expected DE frames including logo blend"
    );
    let l2 = session
        .uc
        .mem_read_as_vec(0x3802_4640, 304 * 82 * 3)
        .expect("read decoded logo");
    let l2_nz = l2.iter().filter(|&&b| b != 0).count();
    assert_eq!(l2_nz, 40_052, "unexpected LZ4-decoded welcome logo non-zero byte count");

    let wb1 = session
        .uc
        .mem_read_as_vec(0x2ffb_d040, 466 * 155 * 2)
        .expect("read DE wb1 buffer");
    let wb1_nz = wb1.iter().filter(|&&b| b != 0).count();
    assert!(wb1_nz > 10_000, "expected blended logo pixels in wb1, got {wb1_nz}");

    let (fb_ptr, fb_seq) = session.fb_info();
    assert_eq!(fb_ptr, Some(0x3813_7040), "expected full PSRAM framebuffer base");
    assert!(fb_seq >= 4, "expected all 4 SDMA2 bands copied");
    let rgba = session
        .read_framebuffer_rgba(466, 466)
        .expect("read 466x466 RGBA framebuffer");
    assert_eq!(rgba.len(), 466 * 466 * 4);
    let lit_px = rgba.chunks_exact(4).filter(|p| p[0] > 0 || p[1] > 0 || p[2] > 0).count();
    assert!(lit_px > 2_000, "expected lit logo pixels in 466x466 RGBA framebuffer, got {lit_px}");

    // Verify wb0 (0x2ff8_8000) was NOT polluted by disabled DE layers.
    let wb0 = session
        .uc
        .mem_read_as_vec(0x2ff8_8000, 466 * 155 * 2)
        .expect("read DE wb0 buffer");
    let wb0_nz = wb0.iter().filter(|&&b| b != 0).count();
    assert_eq!(wb0_nz, 0, "expected wb0 clear band to remain black when DE_CTL layer bits are 0");
}

#[test]
fn real_firmware_boots_launcher_and_renders_view_76() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        eprintln!("skipping real launcher test: OTA or NOR dump not present");
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let (report, fb_rgba) =
        run_boot_with_fb(&ota, 200_000_000, true, false).expect("run_boot_with_fb");
    assert_eq!(report.fb_addr, Some(0x3813_7040), "expected full 466x466 PSRAM fb");
    assert!(report.fb_frame_count >= 8, "expected view 76 frame updates, got {}", report.fb_frame_count);
    let rgba = fb_rgba.expect("expected captured 466x466 RGBA framebuffer");
    assert_eq!(rgba.len(), 466 * 466 * 4);
    let px_lum = |x: usize, y: usize| -> u32 {
        let i = (y * 466 + x) * 4;
        rgba[i] as u32 + rgba[i + 1] as u32 + rgba[i + 2] as u32
    };
    // Globe icon (top-left of "Language" header, ~x=135..175, y=40..78) must have lit white pixels.
    let globe_lit = (40..78)
        .flat_map(|y| (135..175).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) > 400)
        .count();
    assert!(globe_lit > 120, "expected globe icon pixels in language_view header, got {globe_lit}");
    // "Language" header (sans32 A1 continuous bitstream) next to the globe icon.
    let language_lit = (40..78)
        .flat_map(|y| (180..330).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) > 400)
        .count();
    assert!(language_lit > 600, "expected 'Language' A1 header pixels, got {language_lit}");
    // "Next" button label (sans32 A1) inside bottom pill.
    let next_lit = (380..425)
        .flat_map(|y| (190..280).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) > 400)
        .count();
    assert!(next_lit > 250, "expected 'Next' A1 button pixels, got {next_lit}");
    // Card interior (#101010 = rgb(16,16,16)) around (x=100..140, y=180..250) must be uniform dark grey, not black.
    let card_fill_px = (180..250)
        .flat_map(|y| (100..140).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) >= 30 && px_lum(x, y) <= 90)
        .count();
    assert!(card_fill_px > 2_000, "expected #101010 card fill via DE_CTL bit 5, got {card_fill_px}");
    // Selected "English" text rendered via ROM strcat (0x7054) + sans40.font inside card center.
    let english_lit = (195..255)
        .flat_map(|y| (160..310).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) > 400)
        .count();
    assert!(english_lit > 600, "expected 'English' text pixels inside language card, got {english_lit}");
    // Unselected "Deutsch" text rendered in muted grey below "English".
    let deutsch_lit = (260..310)
        .flat_map(|y| (150..315).map(move |x| (x, y)))
        .filter(|&(x, y)| px_lum(x, y) > 120 && px_lum(x, y) < 400)
        .count();
    assert!(deutsch_lit > 300, "expected 'Deutsch' text pixels inside language card, got {deutsch_lit}");
}

#[test]
fn firmware_profile_resolves_v106_signatures_and_skips_unknown_images() {
    let empty = FirmwareProfile::detect(&vec![0u8; 4096]);
    assert!(empty.bt_ipc_sem_wait.is_none());
    assert!(empty.main_recv_msg.is_none());
    assert!(empty.bind_is_bound_call.is_none());
    assert!(empty.bind_state_addr.is_none());
    assert!(empty.res_file_check_ret.is_none());

    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    if !ota_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let p = FirmwareProfile::detect(ota.zephyr_xip_bytes());
    assert_eq!(p.bt_ipc_sem_wait, Some(0x100d_c6ca));
    assert_eq!(p.main_recv_msg, Some(0x1000_2646));
    assert_eq!(p.bind_is_bound_call, Some(0x1009_a522));
    assert_eq!(p.bind_state_addr, Some(0x3800_7bfd));
    assert_eq!(p.res_file_check_ret, Some(0x100f_7524));
    assert_eq!(p.tp_queue_addr, Some(0x3801_f9d8));
    assert_eq!(p.lv_touch_state_addr, Some(0x3800_a388));
    assert_eq!(p.lv_touch_rb_addr, Some(0x3800_4268));
    assert_eq!(p.rbuf_put_addr, Some(0x100e_d4c0));
    assert_eq!(p.lvgl_task_handler_addr, Some(0x1008_1030));
    assert_eq!(p.lv_crown_rb_addr, Some(0x3800_18e8));
    assert_eq!(p.surface_get_draw_buf_hook, Some(0x1008_4716));
    assert_eq!(p.view_cache_set_focus_view_addr, Some(0x100e_fd5c));
    assert_eq!(p.g_view_cache_addr, Some(0x3800_9928));
    assert_eq!(p.plate_dial_tick_addr, Some(0x100d_9188));
    assert_eq!(p.plate_dial_ctx_hook, Some(0x1015_c9e4));
    assert_eq!(p.rtc_cache_holder_addr, Some(0x3800_7dc0));
    assert_eq!(p.ui_vsync_cb_addr, Some(0x1007_da10));
    assert_eq!(p.bind_event_cb_addr, Some(0x1008_e9f8));
    assert_eq!(p.ble_is_connected_addr, Some(0x100f_4fbc));
    assert_eq!(p.bind_result_done_addr, Some(0x1009_8d28));
    assert_eq!(p.k_thread_priority_set_addr, Some(0x100f_05d4));
    assert_eq!(p.go_home_addr, Some(0x100f_4510));
    assert_eq!(p.open_app_list_addr, Some(0x100d_2100));
    assert_eq!(p.gui_thread_check_addr, Some(0x100a_4682));
    assert_eq!(p.sw_lz4_addr, Some(0x1007_75c0));
    assert_eq!(p.sw_memcpy_addr, Some(0x1009_1a64));
}

#[test]
fn real_firmware_boots_dial_ui_via_ui_step_loop() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut session = EmulatorSession::new(ota).expect("create EmulatorSession");
    session.set_skip_oobe(true);
    // Mirror ui.rs's full-speed burst loop (step_n(250_000) until fb_frame >= 8) on live clock.
    for _ in 0..2_000 {
        let (_, fb_frame) = session.fb_info();
        if fb_frame >= 8 || session.total_steps >= 200_000_000 {
            break;
        }
        session.step_n(250_000).expect("step_n ok");
        assert!(session.stop_reason.is_none(), "UI boot halted: {:?}", session.stop_reason);
    }
    let (fb_ptr, fb_frame) = session.fb_info();
    assert_eq!(fb_ptr, Some(0x3813_7040), "expected full PSRAM framebuffer");
    assert!(fb_frame >= 8, "expected UI loop to paint dial_ui (got {fb_frame} frames at {} steps)", session.total_steps);
    let rgba = session
        .read_framebuffer_rgba(466, 466)
        .expect("read 466x466 RGBA framebuffer");
    let non_black = rgba
        .chunks_exact(4)
        .filter(|p| p[3] == 255 && (p[0] > 8 || p[1] > 8 || p[2] > 8))
        .count();
    assert!(non_black > 140_000, "expected full CW06G_187_04@LC pixels, got {non_black}");
}

#[test]
fn real_firmware_boots_dial_ui_view_59() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        eprintln!("skipping real dial_ui test: OTA or NOR dump not present");
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let fixed_time = chrono::NaiveDate::from_ymd_opt(2026, 12, 22)
        .and_then(|d| d.and_hms_opt(16, 0, 0));
    let (report, fb_rgba) = run_boot_with_options(&ota, 200_000_000, true, true, fixed_time)
        .expect("run_boot_with_options skip_oobe");
    assert!(
        matches!(report.fb_addr, Some(0x3813_7040) | Some(0x381a_1100)),
        "expected full 466x466 PSRAM fb, got {:?}",
        report.fb_addr
    );
    assert!(report.fb_frame_count >= 8, "expected dial_ui frame updates, got {}", report.fb_frame_count);
    let rgba = fb_rgba.expect("expected captured 466x466 RGBA framebuffer");
    assert_eq!(rgba.len(), 466 * 466 * 4);
    // After fixing ROM cbvprintf->snprintf_out (0x0000_707c), the unmodified firmware resolves
    // and loads the user's real active custom watchface (`Krono_PipBoy3000_01`) from NOR flash.
    let green_phosphor = rgba
        .chunks_exact(4)
        .filter(|p| p[3] == 255 && p[1] > p[0].saturating_add(40) && p[1] > 120)
        .count();
    let non_black = rgba
        .chunks_exact(4)
        .filter(|p| p[3] == 255 && (p[0] > 8 || p[1] > 8 || p[2] > 8))
        .count();
    assert!(
        green_phosphor > 8_000 || non_black > 140_000,
        "expected rendered dial_ui pixels (green_phosphor={green_phosphor}, non_black={non_black})"
    );
    assert!(
        report
            .rom_calls
            .iter()
            .any(|l| l.contains("Krono_PipBoy3000_01") || l.contains("plate_management_open")),
        "expected real active watchface load from NOR flash"
    );
}

