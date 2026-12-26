use super::*;
use std::path::Path;

/// Traces who calls the firmware's button/key event dispatcher (`0x1010_2588`, the
/// `key_event = 0x%0x` fn that fans out to `0x3800_78e4` handlers) after emulating the
/// real ATS3085S PMU onoff-key hardware: `0x4000_4100` bit 16 (`PMU_KEY_PRESSED`) low,
/// then `PMU_IRQ_EN`/`PMU_IRQ_SRC` edge (`0x4000_4228` bit 2 -> IRQ 51, `exc 67`).
#[test]
#[ignore]
fn probe_onoff_key_hw_to_key_event() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    if !ota_path.exists() {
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
    // Hook the button key event dispatcher and the button handler registry.
    session
        .uc
        .add_code_hook(0x1010_2588, 0x1010_2588, |uc, _addr, _size| {
            let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            eprintln!("[KEY-EVENT] event=0x{r0:08x}");
        })
        .expect("add key event hook");
    session
        .uc
        .add_code_hook(0x1001_dca4, 0x1001_dca4, |uc, _addr, _size| {
            let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            eprintln!("[KEY-REG] handler=0x{r0:08x}");
        })
        .expect("add key reg hook");
    let poll_en = session.mmio.borrow().read_counts.get(&0x4000_4100).copied().unwrap_or(0);
    eprintln!("[KEY] PMU_CHG_ST 0x40004100 polls before={poll_en}");
    // Emulate onoff key press: PMU_CHG_ST bit 16 (PMU_KEY_PRESSED) goes LOW (active low).
    session.mmio.borrow_mut().regs.insert(0x4000_4100, 0);
    // Edge on PMU_IRQ_SRC bit 2 (key) + PMU_IRQ_EN enabling it.
    let cur = session.mmio.borrow().regs.get(&0x4000_4228).copied().unwrap_or(0);
    session.mmio.borrow_mut().regs.insert(0x4000_4228, cur | 0x04);
    session.mmio.borrow_mut().pmuadc_irq_pending = true;
    for _ in 0..120 {
        let _ = session.step_n(200_000);
    }
    let pmu_reads: Vec<String> = session
        .mmio
        .borrow()
        .recent
        .iter()
        .filter(|a| (0x4000_4000..0x4000_4300).contains(&a.addr))
        .map(|a| {
            format!(
                "{} pc=0x{:08x} addr=0x{:08x} val=0x{:x}",
                if a.is_write { "W" } else { "R" },
                a.pc,
                a.addr,
                a.value
            )
        })
        .collect();
    for l in pmu_reads.iter().take(40) {
        eprintln!("[KEY-PMU] {l}");
    }
    // Release: bit 16 high again, new edge.
    session.mmio.borrow_mut().regs.insert(0x4000_4100, 1 << 16);
    let cur = session.mmio.borrow().regs.get(&0x4000_4228).copied().unwrap_or(0);
    session.mmio.borrow_mut().regs.insert(0x4000_4228, cur | 0x04);
    session.mmio.borrow_mut().pmuadc_irq_pending = true;
    for _ in 0..200 {
        let _ = session.step_n(200_000);
    }
    let poll_after = session.mmio.borrow().read_counts.get(&0x4000_4100).copied().unwrap_or(0);
    eprintln!("[KEY] PMU_CHG_ST polls after={poll_after}");
    for l in session.logs.iter().filter(|l| {
        let l = l.to_ascii_lowercase();
        l.contains("key") || l.contains("button") || l.contains("view ")
    }) {
        eprintln!("[KEY-LOG] {l}");
    }
}

/// Traces the full tp driver event chain after a pure hardware GPIOB pin 31 touch IRQ:
/// `0x1008_4c00` (GPIO TP INT cb) -> async `I2C_0` -> `0x1012_8898` (packet completion ->
/// `blx [ctx]` event dispatch) -> `0x1019_d451` (notify listener) -> screen work `0x1019_b68d`
/// -> `tpkey` read `0x1019_d4b0` -> LVGL glue `0x1008_0cd4` -> `rbuf_put(lv_touch_rb)`.
#[test]
#[ignore]
fn probe_tp_queue_to_rb_drain() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    if !ota_path.exists() {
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
    let rb = session.hook_state.borrow().profile.lv_touch_rb_addr.unwrap();
    let rb_ht = |s: &EmulatorSession| -> (u32, u32) {
        let mut h = [0u8; 8];
        s.uc.mem_read(rb, &mut h).unwrap();
        (
            u32::from_le_bytes([h[0], h[1], h[2], h[3]]),
            u32::from_le_bytes([h[4], h[5], h[6], h[7]]),
        )
    };
    eprintln!("[DRAIN] booted idle steps={}", session.total_steps);
    session
        .uc
        .add_code_hook(0x1008_4c00, 0x1008_4c00, |uc, _addr, _size| {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            eprintln!("[TP-GPIO] lr=0x{lr:08x}");
        })
        .expect("add tp gpio cb hook");
    session
        .uc
        .add_code_hook(0x1012_8898, 0x1012_8898, |uc, _addr, _size| {
            let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0);
            let mut c4 = [0u8; 4];
            let _ = uc.mem_read(r0, &mut c4);
            let cb = u32::from_le_bytes(c4);
            eprintln!("[TP-COMP] ctx=0x{r0:08x} [ctx]=0x{cb:08x} arg2=0x{r1:08x}");
        })
        .expect("add tp completion hook");
    session
        .uc
        .add_code_hook(0x1019_d450, 0x1019_d450, |uc, _addr, _size| {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0);
            let mut ev = [0u8; 12];
            let _ = uc.mem_read(r1, &mut ev);
            eprintln!("[TP-NOTIFY] lr=0x{lr:08x} ev={ev:02x?}");
        })
        .expect("add notify hook");
    session
        .uc
        .add_code_hook(0x100f_7450, 0x100f_7450, |uc, _addr, _size| {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0);
            eprintln!("[WORK-SUB] lr=0x{lr:08x} obj=0x{r0:08x} arg=0x{r1:08x}");
        })
        .expect("add work submit hook");
    session
        .uc
        .add_code_hook(0x1019_b68c, 0x1019_b68c, |uc, _addr, _size| {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            eprintln!("[SCREEN-WORK] lr=0x{lr:08x}");
        })
        .expect("add screen work hook");
    session
        .uc
        .add_code_hook(0x1019_d4b0, 0x1019_d4b0, |uc, _addr, _size| {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            eprintln!("[TP-READ] lr=0x{lr:08x}");
        })
        .expect("add tpkey read hook");
    session
        .uc
        .add_code_hook(0x1008_0cd4, 0x1008_0cd4, |uc, _addr, _size| {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            let mut ev = [0u8; 12];
            let _ = uc.mem_read(r0, &mut ev);
            eprintln!("[LVGL-GLUE] lr=0x{lr:08x} ev={ev:02x?}");
        })
        .expect("add lvgl glue hook");
    session
        .uc
        .add_code_hook(0x100e_d4c0, 0x100e_d4c0, |uc, _addr, _size| {
            let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0);
            let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0);
            if r0 == 0x3800_4268 {
                let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0);
                eprintln!("[RB-PUT] lr=0x{lr:08x} size={r2}");
            }
        })
        .expect("add rbuf_put hook");
    // Dump tp driver context before the touch
    let tp = session.uc.mem_read_as_vec(0x3800_8030, 0x60).unwrap_or_default();
    let screen = session.uc.mem_read_as_vec(0x3800_8ec4, 0x20).unwrap_or_default();
    eprintln!("[DRAIN] tp_ctx={tp:02x?}");
    eprintln!("[DRAIN] screen_ctx={screen:02x?}");
    eprintln!("[DRAIN] rb_before={:?}", rb_ht(&session));
    session.trigger_touch_irq(233, 405, true);
    for _ in 0..30 {
        let _ = session.step_n(200_000);
    }
    eprintln!("[DRAIN] after press rb={:?}", rb_ht(&session));
    session.trigger_touch_irq(233, 405, false);
    for _ in 0..300 {
        let _ = session.step_n(200_000);
    }
    eprintln!("[DRAIN] after release+300 bursts rb={:?}", rb_ht(&session));
    let tp2 = session.uc.mem_read_as_vec(0x3800_8030, 0x60).unwrap_or_default();
    let screen2 = session.uc.mem_read_as_vec(0x3800_8ec4, 0x20).unwrap_or_default();
    eprintln!("[DRAIN] tp_ctx_after={tp2:02x?}");
    eprintln!("[DRAIN] screen_ctx_after={screen2:02x?}");
    let _ = session.pump_lvgl_task_handler();
    for _ in 0..80 {
        let _ = session.step_n(200_000);
    }
    eprintln!("[DRAIN] after pump rb={:?}", rb_ht(&session));
}

