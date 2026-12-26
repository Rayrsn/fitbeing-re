use super::*;

#[test]
fn worker_end_to_end_crown_notif_and_fps() {
    let ota_path = PathBuf::from(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let mut w = EmuWorker::spawn(ota_path, true, 78, true).expect("spawn EmuWorker");
    let wait_for = |w: &mut EmuWorker, ms: u64| -> Option<Arc<Vec<u8>>> {
        let t0 = Instant::now();
        let mut last_fb = None;
        while t0.elapsed() < Duration::from_millis(ms) {
            if let Some(fb) = w.poll_snapshot() {
                last_fb = Some(fb);
            }
            thread::sleep(Duration::from_millis(15));
        }
        last_fb
    };
    // Wait for DisplayReady + fb_seq >= 8 (real boot through worker thread).
    let t_boot = Instant::now();
    while t_boot.elapsed() < Duration::from_secs(25) {
        let _ = w.poll_snapshot();
        if w.snap.boot_stage == BootStage::DisplayReady && w.snap.fb_seq >= 8 {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(w.snap.boot_stage, BootStage::DisplayReady);
    let boot_s = t_boot.elapsed().as_secs_f32();
    // Wait for watchface to actually settle at idle (wfi > 245), capturing latest fb.
    let mut last_settled_fb: Option<Arc<Vec<u8>>> = None;
    let t_settle = Instant::now();
    while t_settle.elapsed() < Duration::from_secs(20) {
        if let Some(fb) = w.poll_snapshot() {
            last_settled_fb = Some(fb);
        }
        if w.snap.idle_wfi_hits > 245 && last_settled_fb.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let home_initial = wait_for(&mut w, 1_500)
        .or(last_settled_fb)
        .expect("initial watchface");
    let _ = &home_initial;
    eprintln!(
        "[WORKER-BENCH] boot={boot_s:.2}s aot={} watchface: top_vid={:?} mips={:.1} fb/s={:.1} steps={} wfi={}",
        w.snap.aot_active, w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps, w.snap.total_steps, w.snap.idle_wfi_hits
    );
    assert_eq!(w.snap.topmost_view_id, Some(59));

    // 1. Crown button -> apps_view (134), then crown scroll 3x (pressed: true, diff: 12).
    w.send(EmuCmd::CrownButton);
    let app_before = wait_for(&mut w, 2_500).expect("apps_view frame");
    assert_eq!(w.snap.topmost_view_id, Some(134), "expected apps_view 134");
    let mut app_after = app_before.clone();
    for _ in 0..3 {
        w.send(EmuCmd::Crown { diff: 12, pressed: true });
        if let Some(fb) = wait_for(&mut w, 500) {
            app_after = fb;
        }
    }
    if let Some(fb) = wait_for(&mut w, 600) {
        app_after = fb;
    }
    let app_diff = app_before
        .chunks_exact(4)
        .zip(app_after.chunks_exact(4))
        .filter(|(a, b)| {
            (a[0] as i32 - b[0] as i32).abs()
                + (a[1] as i32 - b[1] as i32).abs()
                + (a[2] as i32 - b[2] as i32).abs()
                > 30
        })
        .count();
    let app_green = app_after
        .chunks_exact(4)
        .filter(|p| p[1] > 140 && p[0] < 120 && p[2] < 120)
        .count();
    eprintln!(
        "[WORKER-BENCH] apps_view: top_vid={:?} diff={app_diff} green_px={app_green} mips={:.1} fb/s={:.1}",
        w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps
    );
    assert!(app_diff > 10_000, "worker crown scroll should move apps_view, got {app_diff}");
    assert!(app_green > 8_000, "worker apps_view icons should survive scroll, got {app_green}");

    // 2. Side button -> sport_list_view (88), then crown scroll 3x.
    w.send(EmuCmd::SideButton);
    let sport_before = wait_for(&mut w, 2_500).expect("sport_list frame");
    assert_eq!(w.snap.topmost_view_id, Some(88), "expected sport_list_view 88");
    let mut sport_after = sport_before.clone();
    for _ in 0..3 {
        w.send(EmuCmd::Crown { diff: 12, pressed: true });
        if let Some(fb) = wait_for(&mut w, 500) {
            sport_after = fb;
        }
    }
    if let Some(fb) = wait_for(&mut w, 600) {
        sport_after = fb;
    }
    let sport_diff = sport_before
        .chunks_exact(4)
        .zip(sport_after.chunks_exact(4))
        .filter(|(a, b)| {
            (a[0] as i32 - b[0] as i32).abs()
                + (a[1] as i32 - b[1] as i32).abs()
                + (a[2] as i32 - b[2] as i32).abs()
                > 30
        })
        .count();
    eprintln!(
        "[WORKER-BENCH] sport_list_view: top_vid={:?} diff={sport_diff} mips={:.1} fb/s={:.1}",
        w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps
    );
    assert!(sport_diff > 10_000, "worker crown scroll should move sport_list_view, got {sport_diff}");

    // 3. Crown button from sport_list_view -> wait for real return to watchface view 59!
    //    (go_home tears down sport_list_view and rebuilds the 3-view launcher carousel ~6.6s).
    w.send(EmuCmd::CrownButton);
    let mut home = sport_after.clone();
    let t_home = Instant::now();
    while t_home.elapsed() < Duration::from_secs(15) {
        if let Some(fb) = w.poll_snapshot() {
            home = fb;
        }
        if w.snap.topmost_view_id == Some(59) {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let _ = wait_for(&mut w, 500).map(|fb| home = fb);
    eprintln!(
        "[WORKER-BENCH] after CrownButton(home): top_vid={:?} elapsed={:.2}s mips={:.1} fb/s={:.1}",
        w.snap.topmost_view_id, t_home.elapsed().as_secs_f32(), w.snap.emu_mips, w.snap.emu_fps
    );
    assert_eq!(w.snap.topmost_view_id, Some(59), "expected CrownButton from sport_list_view to return to view 59");

    // 4. Swipe down -> notifications (67), then swipe up -> close back to view 59!
    let mut notif_open = home.clone();
    w.send(EmuCmd::Touch { x: 233, y: 35, pressed: true });
    for i in 1..=12u16 {
        if let Some(fb) = wait_for(&mut w, 30) {
            notif_open = fb;
        }
        w.send(EmuCmd::Touch { x: 233, y: 35 + (410 - 35) * i / 12, pressed: true });
    }
    w.send(EmuCmd::Touch { x: 233, y: 410, pressed: false });
    if let Some(fb) = wait_for(&mut w, 2_000) {
        notif_open = fb;
    }
    let notif_diff = home
        .chunks_exact(4)
        .zip(notif_open.chunks_exact(4))
        .filter(|(a, b)| {
            (a[0] as i32 - b[0] as i32).abs()
                + (a[1] as i32 - b[1] as i32).abs()
                + (a[2] as i32 - b[2] as i32).abs()
                > 30
        })
        .count();
    eprintln!(
        "[WORKER-BENCH] notif_open: top_vid={:?} diff={notif_diff} mips={:.1} fb/s={:.1}",
        w.snap.topmost_view_id, w.snap.emu_mips, w.snap.emu_fps
    );
    assert_eq!(w.snap.topmost_view_id, Some(67), "expected view 67 notifications topmost");
    assert!(notif_diff > 20_000, "worker swipe should open notifications, got {notif_diff}");

    w.send(EmuCmd::Touch { x: 233, y: 400, pressed: true });
    for i in 1..=12u16 {
        let _ = wait_for(&mut w, 30);
        w.send(EmuCmd::Touch { x: 233, y: 400 - (400 - 80) * i / 12, pressed: true });
    }
    w.send(EmuCmd::Touch { x: 233, y: 80, pressed: false });
    let t_close = Instant::now();
    while t_close.elapsed() < Duration::from_secs(5) {
        let _ = w.poll_snapshot();
        if w.snap.topmost_view_id == Some(59) {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    eprintln!(
        "[WORKER-BENCH] notif_closed: top_vid={:?} elapsed={:.2}s mips={:.1} fb/s={:.1} gpu_jobs={} bt_ready={} bt_acks={}",
        w.snap.topmost_view_id, t_close.elapsed().as_secs_f32(), w.snap.emu_mips, w.snap.emu_fps,
        w.snap.gpu_jobs, w.snap.bt_ready, w.snap.bt_acks
    );
    assert_eq!(w.snap.topmost_view_id, Some(59), "expected swipe-up to close notifications back to view 59");
    assert!(w.snap.gpu_jobs > 100, "expected krono-gpu-de to execute async jobs, got {}", w.snap.gpu_jobs);
    assert!(w.snap.stop_reason.is_none());
}

#[test]
fn worker_custom_os_touch_buttons_and_crown() {
    let ota_path = PathBuf::from("/tmp/opencode/krono_os.ota");
    if !ota_path.is_file() {
        assert!(
            std::env::var_os("KRONO_REQUIRE_CUSTOM_OS").is_none(),
            "KRONO_REQUIRE_CUSTOM_OS=1 but {} is missing — run ./scripts/run_os.sh --test",
            ota_path.display()
        );
        return;
    }
    let mut w = EmuWorker::spawn(ota_path, false, 80, true).expect("spawn custom OS worker");
    let wait_fb_after = |w: &mut EmuWorker, min_seq: usize, ms: u64| -> Option<Arc<Vec<u8>>> {
        let t0 = Instant::now();
        let mut last = None;
        while t0.elapsed() < Duration::from_millis(ms) {
            if let Some(fb) = w.poll_snapshot() {
                last = Some(fb);
            }
            if w.snap.fb_seq > min_seq && last.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(15));
        }
        last
    };
    let fb_diff = |a: &[u8], b: &[u8]| -> usize {
        a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(x, y)| x != y).count()
    };
    let wait_fb_diff = |w: &mut EmuWorker, baseline: &[u8], min_diff: usize, ms: u64| -> (Arc<Vec<u8>>, usize) {
        let t0 = Instant::now();
        let mut last: Option<Arc<Vec<u8>>> = None;
        let mut best_diff = 0usize;
        while t0.elapsed() < Duration::from_millis(ms) {
            if let Some(fb) = w.poll_snapshot() {
                let d = fb_diff(baseline, &fb);
                best_diff = best_diff.max(d);
                last = Some(fb);
                if d >= min_diff {
                    return (last.unwrap(), d);
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        (last.unwrap_or_else(|| Arc::new(baseline.to_vec())), best_diff)
    };
    let watch_fb = wait_fb_after(&mut w, 0, 15_000).expect("initial custom OS watchface");
    assert_eq!(w.snap.boot_stage, BootStage::DisplayReady);
    assert!(w.snap.stop_reason.is_none(), "halted at boot: {:?}", w.snap.stop_reason);

    // 1. Exact watch_bezel.rs click sequence on Settings gear complication (318, 342): false -> true -> false.
    w.send(EmuCmd::Touch { x: 318, y: 342, pressed: false });
    w.send(EmuCmd::Touch { x: 318, y: 342, pressed: true });
    thread::sleep(Duration::from_millis(80));
    w.send(EmuCmd::Touch { x: 318, y: 342, pressed: false });
    let (settings_fb, diff_settings) = wait_fb_diff(&mut w, &watch_fb, 5_000, 15_000);
    assert!(diff_settings >= 5_000, "EmuWorker tap on Settings gear failed (diff={diff_settings})");
    assert!(w.snap.stop_reason.is_none());

    // 2. CrownButton returns Home from Settings.
    w.send(EmuCmd::CrownButton);
    let (home_fb, diff_home) = wait_fb_diff(&mut w, &settings_fb, 5_000, 15_000);
    assert!(diff_home >= 5_000, "EmuWorker CrownButton home failed (diff={diff_home})");
    assert!(w.snap.stop_reason.is_none());

    // 3. SideButton jumps directly to Stopwatch.
    w.send(EmuCmd::SideButton);
    let (sw_fb, diff_sw) = wait_fb_diff(&mut w, &home_fb, 5_000, 15_000);
    assert!(diff_sw >= 5_000, "EmuWorker SideButton failed (diff={diff_sw})");

    // 4. Crown scroll wheel cycles to next screen (Settings).
    w.send(EmuCmd::Crown { diff: 12, pressed: true });
    let (_next_fb, diff_crown) = wait_fb_diff(&mut w, &sw_fb, 5_000, 15_000);
    assert!(diff_crown >= 5_000, "EmuWorker Crown scroll failed (diff={diff_crown})");
    assert!(w.snap.stop_reason.is_none());
}
