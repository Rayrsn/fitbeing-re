use super::*;
use std::path::Path;

#[test]
fn custom_os_survives_wfi_idle_and_handles_touch_irq() {
    let ota_path = Path::new("/tmp/opencode/krono_os.ota");
    if !ota_path.is_file() {
        assert!(
            std::env::var_os("KRONO_REQUIRE_CUSTOM_OS").is_none(),
            "KRONO_REQUIRE_CUSTOM_OS=1 but {} is missing — run ./scripts/run_os.sh --test",
            ota_path.display()
        );
        return;
    }
    let fb_diff = |a: &[u8], b: &[u8]| -> usize {
        a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(x, y)| x != y).count()
    };
    let wait_settled = |s: &mut EmulatorSession, baseline: &[u8], min_diff: usize, wait_sdma: bool| -> Vec<u8> {
        let seq_start = s.fb_info().1;
        let mut last = baseline.to_vec();
        for _ in 0..800 {
            let _ = s.step_n(500_000);
            if wait_sdma && s.fb_info().1 <= seq_start {
                continue;
            }
            if let Some(fb) = s.read_framebuffer_rgba(466, 466) {
                let d = fb_diff(baseline, &fb);
                last = fb;
                if d >= min_diff {
                    return last;
                }
            }
        }
        last
    };
    let tap = |s: &mut EmulatorSession, x: u16, y: u16| {
        let w_before = s.idle_wfi_hits;
        s.trigger_touch_irq(x, y, true);
        for _ in 0..80 {
            let _ = s.step_n(250_000);
            if s.idle_wfi_hits >= w_before + 2 {
                break;
            }
        }
        let w_mid = s.idle_wfi_hits;
        s.trigger_touch_irq(x, y, false);
        for _ in 0..80 {
            let _ = s.step_n(250_000);
            if s.idle_wfi_hits >= w_mid + 2 {
                break;
            }
        }
    };
    let save_png = |rgba: &[u8], path: &str| {
        let _ = image::RgbaImage::from_raw(466, 466, rgba.to_vec())
            .unwrap()
            .save(path);
    };

    let ota = OtaImage::from_file(ota_path).expect("load krono_os.ota");
    let mut s = EmulatorSession::new_with_nor(ota, None).expect("session");
    s.running = true;
    for _ in 0..120 {
        let _ = s.step_n(250_000);
        if s.boot_stage == BootStage::DisplayReady && s.idle_wfi_hits >= 2 {
            break;
        }
    }
    assert_eq!(s.stop_reason, None, "unexpected halt during boot: {:?}", s.stop_reason);
    assert_eq!(s.boot_stage, BootStage::DisplayReady);
    let fb_solar = s.read_framebuffer_rgba(466, 466).expect("solar watchface fb");
    save_png(&fb_solar, "/tmp/opencode/krono_os_v080_solar.png");

    // Run well past the old 5,008-hit false-positive MMIO polling threshold!
    let w0 = s.idle_wfi_hits;
    for _ in 0..1500 {
        let _ = s.step_n(60_000);
        assert_eq!(s.stop_reason, None, "false-positive halt @ wfi={}: {:?}", s.idle_wfi_hits, s.stop_reason);
        if s.idle_wfi_hits >= w0 + 700 {
            break;
        }
    }
    assert!(s.idle_wfi_hits >= w0 + 700);

    // Cycle to Chronograph watchface (tap top center pill @ (233, 88))
    tap(&mut s, 233, 88);
    let fb_chrono = wait_settled(&mut s, &fb_solar, 10_000, true);
    assert!(fb_diff(&fb_solar, &fb_chrono) > 10_000, "expected Chronograph face switch");
    save_png(&fb_chrono, "/tmp/opencode/krono_os_v080_chrono.png");

    // Cycle to Activity Rings watchface
    tap(&mut s, 233, 88);
    let fb_rings = wait_settled(&mut s, &fb_chrono, 10_000, true);
    assert!(fb_diff(&fb_chrono, &fb_rings) > 10_000, "expected Activity Rings face switch");
    save_png(&fb_rings, "/tmp/opencode/krono_os_v080_rings.png");

    // Cycle back to Solar Minimal
    tap(&mut s, 233, 88);
    let fb_solar2 = wait_settled(&mut s, &fb_rings, 10_000, true);
    assert!(fb_diff(&fb_rings, &fb_solar2) > 10_000, "rings->solar diff={}", fb_diff(&fb_rings, &fb_solar2));

    // Tap the Settings gear complication @ (318, 342) -> Control Center
    tap(&mut s, 318, 342);
    let fb_ctrl = wait_settled(&mut s, &fb_solar2, 10_000, true);
    assert_eq!(s.stop_reason, None);
    assert!(fb_diff(&fb_solar2, &fb_ctrl) > 10_000, "expected Control Center screen");
    save_png(&fb_ctrl, "/tmp/opencode/krono_os_v080_control.png");
    assert!(s.dac_pcm_buffered() > 0, "expected DAC_0 UI click audio on tap");

    // Verify Crown button returns Home from Control Center.
    assert!(s.press_crown_button(false));
    let fb_home = wait_settled(&mut s, &fb_ctrl, 10_000, true);
    assert!(fb_diff(&fb_ctrl, &fb_home) > 10_000, "expected CrownButton to return home");

    // Verify Side button jumps directly to Stopwatch.
    assert!(s.press_side_button());
    let fb_sw = wait_settled(&mut s, &fb_home, 10_000, true);
    assert!(fb_diff(&fb_home, &fb_sw) > 10_000, "expected SideButton to open Stopwatch");
    save_png(&fb_sw, "/tmp/opencode/krono_os_v080_stopwatch.png");

    // Verify Crown button returns Home, then opens Health / Sensors.
    assert!(s.press_crown_button(false));
    let fb_home2 = wait_settled(&mut s, &fb_sw, 10_000, true);
    assert!(s.press_crown_button(true));
    let fb_health = wait_settled(&mut s, &fb_home2, 10_000, true);
    assert!(fb_diff(&fb_home2, &fb_health) > 10_000, "expected CrownButton to open Health");
    save_png(&fb_health, "/tmp/opencode/krono_os_v080_health.png");

    // Verify Health's outer cyan ring is cleanly centered (not caught mid-slide!).
    let cyan_xs: Vec<usize> = (0..466)
        .filter(|&x| {
            let i = (405 * 466 + x) * 4;
            fb_health[i + 2] > 180 && fb_health[i] < 100
        })
        .collect();
    let cx_mid = (cyan_xs.first().copied().unwrap_or(0) + cyan_xs.last().copied().unwrap_or(0)) / 2;
    assert!(
        (225..=241).contains(&cx_mid),
        "Health cyan ring off-center at y=405 (mid={cx_mid}, xs={cyan_xs:?})"
    );
}
