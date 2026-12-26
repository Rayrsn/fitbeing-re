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
    let ota = OtaImage::from_file(ota_path).expect("load krono_os.ota");
    let mut s = EmulatorSession::new_with_nor(ota, None).expect("session");
    s.running = true;
    // Boot until watchface renders and enters calm WFI idle.
    for _ in 0..80 {
        let _ = s.step_n(200_000);
        if s.boot_stage == BootStage::DisplayReady && s.idle_wfi_hits >= 2 {
            break;
        }
    }
    assert_eq!(s.stop_reason, None, "unexpected halt during boot: {:?}", s.stop_reason);
    assert_eq!(s.boot_stage, BootStage::DisplayReady);
    let fb_watch = s.read_framebuffer_rgba(466, 466).expect("watchface fb");

    // Run well past the old 5,008-hit false-positive MMIO polling threshold!
    let w0 = s.idle_wfi_hits;
    for _ in 0..800 {
        let _ = s.step_n(60_000);
        assert_eq!(s.stop_reason, None, "false-positive halt @ wfi={}: {:?}", s.idle_wfi_hits, s.stop_reason);
        if s.idle_wfi_hits >= w0 + 700 {
            break;
        }
    }
    assert!(s.idle_wfi_hits >= w0 + 700);

    // Tap the SETTINGS button @ (233, 362) through real GPIOB31 + I2C0 CST816T IRQ (press + release).
    let seq_before = s.fb_info().1;
    s.trigger_touch_irq(233, 362, true);
    for _ in 0..8 {
        let _ = s.step_n(120_000);
    }
    s.trigger_touch_irq(233, 362, false);
    // Pump until the full 220ms eased horizontal slide transition finishes & presents via SDMA2.
    for _ in 0..320 {
        let _ = s.step_n(500_000);
        if s.fb_info().1 > seq_before {
            break;
        }
    }
    assert_eq!(s.stop_reason, None);
    assert!(s.fb_info().1 > seq_before, "expected SETTINGS tap to trigger redraw");
    let fb_settings = s.read_framebuffer_rgba(466, 466).expect("settings fb");
    let img = image::RgbaImage::from_raw(466, 466, fb_settings.clone()).unwrap();
    let _ = img.save("/tmp/opencode/krono_os_v040_settings.png");
    let diff = fb_watch
        .chunks_exact(4)
        .zip(fb_settings.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(diff > 5_000, "expected Settings screen redraw, got diff={diff}");

    // Verify DAC_0 click chirp was emitted when tapping SETTINGS.
    assert!(s.dac_pcm_buffered() > 0, "expected DAC_0 UI click audio on tap");

    // Verify Crown button returns Home from Settings.
    let seq_home = s.fb_info().1;
    assert!(s.press_crown_button(false));
    for _ in 0..320 {
        let _ = s.step_n(500_000);
        if s.fb_info().1 > seq_home {
            break;
        }
    }
    assert_eq!(s.stop_reason, None);
    assert!(s.fb_info().1 > seq_home, "expected CrownButton to return home");

    // Verify Side button jumps directly to Stopwatch.
    let seq_sw = s.fb_info().1;
    assert!(s.press_side_button());
    for _ in 0..320 {
        let _ = s.step_n(500_000);
        if s.fb_info().1 > seq_sw {
            break;
        }
    }
    assert_eq!(s.stop_reason, None);
    assert!(s.fb_info().1 > seq_sw, "expected SideButton to open Stopwatch");
    let fb_sw = s.read_framebuffer_rgba(466, 466).expect("stopwatch fb");
    let _ = image::RgbaImage::from_raw(466, 466, fb_sw)
        .unwrap()
        .save("/tmp/opencode/krono_os_v040_stopwatch.png");

    // Verify Crown button -> Sensors from Watchface (after going home first).
    let seq_h2 = s.fb_info().1;
    assert!(s.press_crown_button(false));
    for _ in 0..320 {
        let _ = s.step_n(500_000);
        if s.fb_info().1 > seq_h2 {
            break;
        }
    }
    let seq_sens = s.fb_info().1;
    assert!(s.press_crown_button(true));
    for _ in 0..320 {
        let _ = s.step_n(500_000);
        if s.fb_info().1 > seq_sens {
            break;
        }
    }
    assert_eq!(s.stop_reason, None);
    assert!(s.fb_info().1 > seq_sens, "expected CrownButton from Watchface to open Sensors");
    let fb_sens = s.read_framebuffer_rgba(466, 466).expect("sensors fb");
    let _ = image::RgbaImage::from_raw(466, 466, fb_sens)
        .unwrap()
        .save("/tmp/opencode/krono_os_v040_sensors.png");
}
