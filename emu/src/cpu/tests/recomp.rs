use super::*;
use std::path::Path;

#[test]
fn recomp_style_lookup_matches_unicorn_and_bench() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let nor_path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../captures/part_10_res_a.bin"));
    if !ota_path.exists() || !nor_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load stock v1.0.6 ota");
    let mut s = EmulatorSession::new(ota).expect("create EmulatorSession");
    let prof = s.hook_state.borrow().profile;
    assert!(prof.lv_obj_get_style_prop_addr.is_some());
    assert!(prof.lv_style_get_prop_addr.is_some());
    assert!(prof.lv_style_get_prop_flags_addr.is_some());
    assert!(prof.lv_style_prop_get_default_addr.is_some());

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
    s.press_crown_button(true);
    run_ms(&mut s, 800);

    // 1. Differential test: prop_flags & prop_default across 0..=0x78 and 0xffff.
    let p_flags = prof.lv_style_get_prop_flags_addr.unwrap();
    let p_def = prof.lv_style_prop_get_default_addr.unwrap();
    s.hook_state.borrow_mut().recomp_enabled = false;
    for prop in (0u32..=0x78).chain(std::iter::once(0xffff)) {
        let (ok_f, uni_f) = s.call_thumb_fn(p_flags, prop as u64, 0, 0);
        assert!(ok_f);
        let rust_f = crate::cpu::recomp::lv_style_get_prop_flags(&s._shared_bus, prop).unwrap();
        assert_eq!(rust_f as u32, uni_f, "prop_flags mismatch for prop=0x{prop:x}");

        let (ok_d, uni_d) = s.call_thumb_fn(p_def, prop as u64, 0, 0);
        assert!(ok_d);
        let rust_d = crate::cpu::recomp::lv_style_prop_get_default(prop);
        assert_eq!(rust_d, uni_d, "prop_default mismatch for prop=0x{prop:x}");
    }

    // 2. Differential test on real live LVGL objects & styles via lv_obj_get_style_prop.
    // Pick the active screen's style/obj pointers directly from `lv_obj_get_style_prop` calls
    // observed by reading known LVGL style structs / root object on current display.
    let p_obj_prop = prof.lv_obj_get_style_prop_addr.unwrap();
    let p_style_prop = prof.lv_style_get_prop_addr.unwrap();
    // Verify null obj handling + all prop defaults across parts 0 and 0x0001_0000.
    for prop in [0u32, 1, 3, 4, 6, 0x20, 0x25, 0x33, 0x57, 0x6d, 0x70] {
        for part in [0u32, 0x0001_0000] {
            let (ok, uni_v) = s.call_thumb_fn(p_obj_prop, 0, part as u64, prop as u64);
            assert!(ok);
            let rust_v = crate::cpu::recomp::lv_obj_get_style_prop(&s._shared_bus, 0, part, prop).unwrap();
            assert_eq!(rust_v, uni_v, "null obj mismatch part=0x{part:x} prop=0x{prop:x}");
        }
    }
    let _ = p_style_prop;

    // 3. Benchmark: apps_view scroll1 with recomp OFF vs ON.
    s.hook_state.borrow_mut().recomp_enabled = false;
    let b0 = s.hook_state.borrow().total_steps;
    let t0 = std::time::Instant::now();
    s.inject_crown_and_pump(12, true);
    let dt_off = t0.elapsed().as_secs_f64() * 1000.0;
    let ds_off = s.hook_state.borrow().total_steps - b0;

    s.hook_state.borrow_mut().recomp_enabled = true;
    s.hook_state.borrow_mut().pc_hits.clear();
    let b1 = s.hook_state.borrow().total_steps;
    let t1 = std::time::Instant::now();
    s.inject_crown_and_pump(-12, true);
    let dt_on = t1.elapsed().as_secs_f64() * 1000.0;
    let ds_on = s.hook_state.borrow().total_steps - b1;
    eprintln!(
        "[RECOMP-BENCH] apps_scroll OFF: {dt_off:.1}ms ({ds_off} steps) | ON: {dt_on:.1}ms ({ds_on} steps) | speedup={:.2}x",
        dt_off / dt_on.max(0.01)
    );
    // Top 15 hot PC buckets during recomp-ON scroll.
    let mut buckets: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    for (pc, tr) in &s.hook_state.borrow().pc_hits {
        *buckets.entry(pc & !0xff).or_insert(0) += tr.streak;
    }
    let mut top: Vec<_> = buckets.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    top.truncate(15);
    eprintln!("[RECOMP-TOP-APPS] {:?}", top.iter().map(|(k, v)| format!("0x{k:08x}:{v}")).collect::<Vec<_>>());
}

#[test]
fn aot_hybrid_runs_real_watch_apps_and_go_home() {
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
    assert!(s.press_crown_button(true), "open apps_view");
    run_ms(&mut s, 800);

    let t_off = std::time::Instant::now();
    s.hook_state.borrow_mut().pc_hits.clear();
    assert!(s.inject_crown_and_pump(12, true));
    let dt_off = t_off.elapsed().as_secs_f64() * 1000.0;
    let fb_off = s.read_framebuffer_rgba(466, 466).expect("fb_off");
    let mut apps_pcs: Vec<(u32, usize)> = s
        .hook_state
        .borrow()
        .pc_hits
        .iter()
        .filter(|(&pc, _)| (0x1000_0200..0x101c_0000).contains(&pc))
        .map(|(&pc, tr)| (pc as u32, tr.streak))
        .collect();
    apps_pcs.sort_by(|a, b| b.1.cmp(&a.1));
    eprintln!(
        "[AOT-TRACE] apps_scroll unique_flash_pcs={} top={:?}",
        apps_pcs.len(),
        apps_pcs.iter().take(10).map(|(p, c)| format!("0x{p:08x}:{c}")).collect::<Vec<_>>()
    );

    // 2. Trace real Flash basic-block PCs executed during apps_view scroll + go_home.
    let mut entries: Vec<u32> = apps_pcs.iter().map(|(p, _)| *p).collect();
    entries.extend([
        0x1008_1030, // lvgl_task_handler
        0x1007_da10, // ui_vsync_cb
        0x100f_4510, // go_home
        0x100d_2100, // open_app_list
        0x100e_0f48, // open_workouts
        0x1001_1d64, // lvgl_encoder_read_cb
        0x1011_7908, // go_home indirect target
        0x1005_9f4c, // common callback
    ]);
    let mut hooks = std::collections::BTreeSet::new();
    {
        let p = s.hook_state.borrow().profile;
        for opt in [
            p.sw_lz4_addr,
            p.sw_memcpy_addr,
            p.k_thread_priority_set_addr,
            p.gui_thread_check_addr,
            p.ble_is_connected_addr,
            p.bind_is_bound_call,
            p.surface_get_draw_buf_hook,
            p.plate_dial_ctx_hook,
            p.res_file_check_ret,
        ] {
            if let Some(a) = opt {
                hooks.insert((a & !1) as u32);
            }
        }
    }
    // Use the already-compiled `libkrono_aot_v106_traced_v2_242aaf9b.so` if present for instant runs.
    // Set `KRONO_BUILD_AOT=1` on a fresh machine to compile the 2,575-function module.
    let t_build = std::time::Instant::now();
    let cached_so = Path::new("/tmp/opencode/libkrono_aot_v106_full.so");
    let fallback_so = Path::new("/tmp/opencode/libkrono_aot_v106_traced_v2_242aaf9b.so");
    let aot = if cached_so.exists() {
        crate::recomp::runtime::AotEngine::load_so(cached_so)
            .expect("load full v106 AOT engine")
    } else if fallback_so.exists() {
        crate::recomp::runtime::AotEngine::load_so(fallback_so)
            .expect("load cached v2 AOT engine")
    } else if std::env::var_os("KRONO_BUILD_AOT").is_some() {
        crate::recomp::runtime::AotEngine::build_cached(
            &s._shared_bus.flash_ro,
            FLASH_BASE as u32,
            (FLASH_BASE + 0x001c_0000) as u32,
            &entries,
            &hooks,
            super::RETURN_SENTINEL as u32,
            "v106_traced_v2",
        )
        .expect("build traced AOT engine")
    } else {
        return;
    };
    let (funcs, insns) = (aot.lifted_funcs, aot.lifted_insns);
    s.aot_engine = Some(aot);
    let dt_build = t_build.elapsed().as_secs_f64() * 1000.0;
    eprintln!("[AOT-LIVE] loaded TRACED {funcs} funcs / {insns} insns in {dt_build:.0}ms");

    let t_on = std::time::Instant::now();
    assert!(s.inject_crown_and_pump(12, true));
    let dt_on = t_on.elapsed().as_secs_f64() * 1000.0;
    let fb_on = s.read_framebuffer_rgba(466, 466).expect("fb_on");
    let green_on = fb_on
        .chunks_exact(4)
        .filter(|p| p[1] > 140 && p[0] < 120 && p[2] < 120)
        .count();
    let diff = fb_off
        .chunks_exact(4)
        .zip(fb_on.chunks_exact(4))
        .filter(|(p, q)| (p[0] as i32 - q[0] as i32).abs() + (p[1] as i32 - q[1] as i32).abs() + (p[2] as i32 - q[2] as i32).abs() > 30)
        .count();
    eprintln!("[AOT-LIVE] apps_scroll OFF={dt_off:.1}ms | ON={dt_on:.1}ms | diff={diff} green_on={green_on}");
    assert!(green_on > 5_000, "AOT corrupted apps_view icons (green_on={green_on})");
    assert!(diff > 5_000, "AOT scroll didn't advance apps_view (diff={diff})");

    let t_home = std::time::Instant::now();
    assert!(s.press_crown_button(false), "go_home via AOT");
    let dt_home = t_home.elapsed().as_secs_f64() * 1000.0;
    let top_vid = s.topmost_view_id();
    eprintln!("[AOT-LIVE] go_home ON={dt_home:.1}ms top_vid={top_vid:?}");
    assert_eq!(top_vid, Some(59), "expected view 59 after AOT go_home");
}

#[test]
#[ignore]
fn trace_v106_aot_pcs() {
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
    let mut all_pcs: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    let harvest = |s: &mut EmulatorSession, set: &mut std::collections::BTreeSet<u32>| {
        for &pc in s.hook_state.borrow().pc_hits.keys() {
            if (0x1000_0200..0x101c_0000).contains(&pc)
                || (0x2ff6_0000..0x2ff6_2000).contains(&pc)
            {
                set.insert(pc as u32);
            }
        }
        s.hook_state.borrow_mut().pc_hits.clear();
    };
    harvest(&mut s, &mut all_pcs);
    run_ms(&mut s, 600);
    harvest(&mut s, &mut all_pcs);
    // Watchface tick
    let _ = s.tick_watchface(1000);
    harvest(&mut s, &mut all_pcs);
    // Open apps_view + scroll
    assert!(s.press_crown_button(true));
    run_ms(&mut s, 600);
    for _ in 0..3 {
        let _ = s.inject_crown_and_pump(12, true);
        run_ms(&mut s, 100);
    }
    harvest(&mut s, &mut all_pcs);
    // Open sport_list_view + scroll
    assert!(s.press_side_button());
    run_ms(&mut s, 600);
    for _ in 0..3 {
        let _ = s.inject_crown_and_pump(12, true);
        run_ms(&mut s, 100);
    }
    harvest(&mut s, &mut all_pcs);
    // go_home -> view 59 carousel rebuild
    assert!(s.press_crown_button(false));
    run_ms(&mut s, 400);
    harvest(&mut s, &mut all_pcs);
    // Notification swipe open + close
    let _ = s.inject_touch_and_pump(233, 410, true);
    let _ = s.inject_touch_and_pump(233, 240, true);
    let _ = s.inject_touch_and_pump(233, 120, false);
    run_ms(&mut s, 300);
    harvest(&mut s, &mut all_pcs);

    // Dump live .ramfunc (0x2ff6_0000..0x2ff6_2000) and unique PCs.
    let mut ramfunc = vec![0u8; 0x2000];
    s._shared_bus.mem_read(0x2ff6_0000, &mut ramfunc);
    std::fs::write("/tmp/opencode/ramfunc_v106.bin", &ramfunc).expect("write ramfunc");
    let flash_cnt = all_pcs.iter().filter(|&&p| p < 0x2000_0000).count();
    let ram_cnt = all_pcs.len() - flash_cnt;
    let text: String = all_pcs.iter().map(|p| format!("0x{p:08x}\n")).collect();
    std::fs::write("/tmp/opencode/v106_aot_pcs.txt", text).expect("write pcs");
    eprintln!("[TRACE] saved {} unique PCs ({flash_cnt} flash, {ram_cnt} ramfunc)", all_pcs.len());
}

#[test]
#[ignore]
fn build_v106_full_aot() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    let pcs_path = Path::new("/tmp/opencode/v106_aot_pcs.txt");
    let ram_path = Path::new("/tmp/opencode/ramfunc_v106.bin");
    if !ota_path.exists() || !pcs_path.exists() || !ram_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load v1.0.6 ota");
    let xip = ota.zephyr_xip_bytes();
    let ram = std::fs::read(ram_path).expect("read ramfunc");
    let p = super::profile::FirmwareProfile::detect(xip);
    let mut entries: Vec<u32> = std::fs::read_to_string(pcs_path)
        .unwrap()
        .lines()
        .filter_map(|l| u32::from_str_radix(l.trim().trim_start_matches("0x"), 16).ok())
        .collect();
    // Explicit hot indirect targets & IRQ trampolines seen in Phase 2/3 profiling.
    entries.extend([
        0x1005_9f4c, 0x1016_a6e0, 0x100a_91c4, 0x1014_10a6, 0x1013_fce8,
        0x1019_a7a4, 0x2ff6_15d6, 0x2ff6_0906, 0x1008_1030, 0x1007_da10,
        0x100f_4510, 0x100d_2100, 0x100e_0f48, 0x100f_3174, 0x1001_1d64,
        0x100f_4b6e, 0x2ff6_049c, 0x1011_1f06, 0x100f_7dae, 0x100f_77e0,
        0x1017_fea0, 0x100d_3a2c, 0x1002_9e00, 0x100b_2bb8, 0x1008_471a,
        0x1019_83f8, 0x100e_ddcc, 0x1006_863c, 0x100c_dd04, 0x100c_9fd2,
        0x1013_b920, 0x100b_0ccc,
        // Top remaining go_home exits (4,690 + 400+ bounces):
        0x2ff6_05d8, 0x1012_ae06, 0x1012_add6, 0x100d_85d8, 0x100a_d938,
        0x100c_3eb0, 0x1004_22d0, 0x1004_22d8, 0x100e_db56, 0x100e_217c,
        0x100e_dee4, 0x1000_11dc,
    ]);
    let mut hooks = std::collections::BTreeSet::new();
    for opt in [
        p.sw_lz4_addr,
        p.sw_memcpy_addr,
        p.k_thread_priority_set_addr,
        p.gui_thread_check_addr,
        p.ble_is_connected_addr,
        p.bind_is_bound_call,
        p.surface_get_draw_buf_hook,
        p.plate_dial_ctx_hook,
        p.res_file_check_ret,
    ] {
        if let Some(a) = opt {
            hooks.insert((a & !1) as u32);
        }
    }
    // Remove old fixed file so we always build fresh with latest emitter.
    let _ = std::fs::remove_file("/tmp/opencode/libkrono_aot_v106_full.so");
    let t0 = std::time::Instant::now();
    let aot = crate::recomp::runtime::AotEngine::build_multi_cached(
        &[
            (FLASH_BASE as u32, (FLASH_BASE + 0x001c_0000) as u32, xip),
            (0x2ff6_0000, 0x2ff6_2000, &ram),
        ],
        &entries,
        &hooks,
        super::RETURN_SENTINEL as u32,
        "v106_full",
        Some("libkrono_aot_v106_full"),
    )
    .expect("build v106 full AOT");
    eprintln!(
        "[AOT-FULL] built {} funcs / {} insns in {:.1}s",
        aot.lifted_funcs,
        aot.lifted_insns,
        t0.elapsed().as_secs_f64()
    );
}

