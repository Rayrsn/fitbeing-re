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

    const PATCHED_OTA_PATH: &str =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_flashdump.ota");
    const WORKER_ADDR: u64 = 0x1005_c250;
    const G_PART_TABLE_PTR: u64 = 0x3801_c9c4;
    const SPI_FLASH_DEV_PTR: u64 = 0x3801_2af4;
    const PART_TABLE_BASE: u64 = 0x3805_0000;
    const FAKE_DEV_ADDR: u64 = 0x3805_1000;
    const FAKE_API_ADDR: u64 = 0x3805_1040;
    const UPLOAD_STUB: u64 = 0x2ff8_0000;
    const READ_STUB: u64 = 0x2ff8_0010;

    fn load_patched_ota() -> Option<OtaImage> {
        let p = Path::new(PATCHED_OTA_PATH);
        if !p.exists() {
            eprintln!("skipping patched worker test: {} not present", p.display());
            return None;
        }
        Some(OtaImage::from_file(p).expect("load patched flashdump ota"))
    }

    fn write_part_entry(
        uc: &mut Unicorn<'static, ()>,
        idx: usize,
        id: u8,
        flags: u8,
        nor_offset: u32,
        size: u32,
    ) {
        let mut entry = [0u8; 0x18];
        entry[0x09] = id;
        entry[0x0a] = flags;
        entry[0x0c..0x10].copy_from_slice(&nor_offset.to_le_bytes());
        entry[0x10..0x14].copy_from_slice(&size.to_le_bytes());
        uc.mem_write(PART_TABLE_BASE + 0x10 + (idx as u64) * 0x18, &entry)
            .expect("write part entry");
    }

    fn synthetic_flash_byte(off: u32) -> u8 {
        ((off.wrapping_mul(37)) ^ (off >> 5) ^ 0xA5) as u8
    }

    #[derive(Default)]
    struct WorkerCapture {
        uploads: Vec<(u32, Vec<u8>)>,
        reads: Vec<(u32, u32, u32)>,
        upload_limit: Option<usize>,
        read_error: Option<i32>,
    }

    fn run_worker_with_mocks(
        ota: &OtaImage,
        upload_cb: u32,
        ctx: u32,
        op: u32,
        setup: impl FnOnce(&mut Unicorn<'static, ()>),
        cap: Rc<RefCell<WorkerCapture>>,
    ) -> u32 {
        let (mut uc, _mmio, _nor, _gpu, _bt, _bus) = setup_unicorn(ota).expect("setup_unicorn");
        uc.mem_write(UPLOAD_STUB, &[0x70, 0x47]).expect("write upload bx lr");
        uc.mem_write(READ_STUB, &[0x70, 0x47]).expect("write read bx lr");

        let cap_hook = Rc::clone(&cap);
        uc.add_code_hook(UPLOAD_STUB, READ_STUB + 2, move |uc, addr, _size| {
            if addr == UPLOAD_STUB {
                let c = uc.reg_read(RegisterARM::R0).unwrap() as u32;
                let buf_ptr = uc.reg_read(RegisterARM::R1).unwrap();
                let len = uc.reg_read(RegisterARM::R2).unwrap() as usize;
                let mut data = vec![0u8; len];
                uc.mem_read(buf_ptr, &mut data).expect("read upload buf");
                let mut st = cap_hook.borrow_mut();
                st.uploads.push((c, data));
                let ret = if let Some(limit) = st.upload_limit {
                    if st.uploads.len() >= limit { 0 } else { 1 }
                } else {
                    1
                };
                uc.reg_write(RegisterARM::R0, ret).expect("set upload ret");
            } else if addr == READ_STUB {
                let dev = uc.reg_read(RegisterARM::R0).unwrap() as u32;
                let off = uc.reg_read(RegisterARM::R1).unwrap() as u32;
                let dst = uc.reg_read(RegisterARM::R2).unwrap();
                let len = uc.reg_read(RegisterARM::R3).unwrap() as u32;
                let mut st = cap_hook.borrow_mut();
                st.reads.push((dev, off, len));
                if let Some(err) = st.read_error {
                    uc.reg_write(RegisterARM::R0, err as u32 as u64)
                        .expect("set read err");
                } else {
                    let bytes: Vec<u8> = (0..len).map(|i| synthetic_flash_byte(off + i)).collect();
                    uc.mem_write(dst, &bytes).expect("write fake flash read");
                    uc.reg_write(RegisterARM::R0, 0).expect("set read ok");
                }
            }
        })
        .expect("add stub hook");

        setup(&mut uc);

        uc.reg_write(RegisterARM::SP, 0x2ff7_8000).expect("SP");
        uc.reg_write(RegisterARM::LR, RETURN_SENTINEL | 1).expect("LR");
        uc.reg_write(RegisterARM::R0, upload_cb as u64).expect("R0");
        uc.reg_write(RegisterARM::R1, ctx as u64).expect("R1");
        uc.reg_write(RegisterARM::R2, op as u64).expect("R2");
        uc.emu_start(WORKER_ADDR | 1, RETURN_SENTINEL, 0, 100_000)
            .expect("emu_start worker");
        uc.reg_read(RegisterARM::R0).expect("read return R0") as u32
    }

    fn install_fake_flash_dev(uc: &mut Unicorn<'static, ()>) {
        uc.mem_write(SPI_FLASH_DEV_PTR, &(FAKE_DEV_ADDR as u32).to_le_bytes())
            .expect("write spi_flash dev ptr");
        uc.mem_write(FAKE_DEV_ADDR + 8, &(FAKE_API_ADDR as u32).to_le_bytes())
            .expect("write dev->api");
        uc.mem_write(FAKE_API_ADDR, &((READ_STUB as u32) | 1).to_le_bytes())
            .expect("write api->read");
    }

    #[test]
    fn flash_dump_worker_op0_streams_part_table() {
        let Some(ota) = load_patched_ota() else { return };
        let table: Vec<u8> = (0..0x300u32)
            .map(|i| ((i.wrapping_mul(13)) ^ 0x5A) as u8)
            .collect();
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        let rc = run_worker_with_mocks(
            &ota,
            (UPLOAD_STUB as u32) | 1,
            0xdead_beef,
            0,
            |uc| {
                uc.mem_write(PART_TABLE_BASE, &table).expect("write table");
                uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                    .expect("write g_part_table");
            },
            Rc::clone(&cap),
        );
        assert_eq!(rc, 0);
        let st = cap.borrow();
        let chunk_lens: Vec<usize> = st.uploads.iter().map(|(_, b)| b.len()).collect();
        assert_eq!(chunk_lens, vec![240, 240, 240, 48]);
        assert!(st.uploads.iter().all(|(c, _)| *c == 0xdead_beef));
        let streamed: Vec<u8> = st.uploads.iter().flat_map(|(_, b)| b.clone()).collect();
        assert_eq!(streamed, table);
        assert!(st.reads.is_empty());
    }

    #[test]
    fn flash_dump_worker_op10_streams_partition_via_real_lookup() {
        let Some(ota) = load_patched_ota() else { return };
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        let rc = run_worker_with_mocks(
            &ota,
            (UPLOAD_STUB as u32) | 1,
            0x1234_5678,
            10,
            |uc| {
                uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                    .expect("write g_part_table");
                // Set active image address inside mirrored slot 0 entry to exercise real 0x1003b24c match
                uc.mem_write(0x2ff6_0008, &0x1000_0000u32.to_le_bytes())
                    .expect("write cur img addr");
                write_part_entry(uc, 0, 2, 0x00, 0x1000_0000, 0x0020_0000);
                // Partition 10 (/NOR:A) with flags=0x0f (shared / non-mirrored)
                write_part_entry(uc, 1, 10, 0x0f, 0x0010_0000, 500);
                install_fake_flash_dev(uc);
            },
            Rc::clone(&cap),
        );
        assert_eq!(rc, 0);
        let st = cap.borrow();
        assert_eq!(
            st.reads,
            vec![
                (FAKE_DEV_ADDR as u32, 0x0010_0000, 240),
                (FAKE_DEV_ADDR as u32, 0x0010_00f0, 240),
                (FAKE_DEV_ADDR as u32, 0x0010_01e0, 20),
            ]
        );
        let chunk_lens: Vec<usize> = st.uploads.iter().map(|(_, b)| b.len()).collect();
        assert_eq!(chunk_lens, vec![240, 240, 20]);
        assert!(st.uploads.iter().all(|(c, _)| *c == 0x1234_5678));
        let streamed: Vec<u8> = st.uploads.iter().flat_map(|(_, b)| b.clone()).collect();
        let expected: Vec<u8> = (0..500u32).map(|i| synthetic_flash_byte(0x0010_0000 + i)).collect();
        assert_eq!(streamed, expected);
    }

    #[test]
    fn flash_dump_worker_error_paths_and_patch_a_bytes() {
        let Some(ota) = load_patched_ota() else { return };
        let xip = ota.zephyr_xip_bytes();
        // Patch A instructions preserved in XIP
        assert_eq!(&xip[0x3dc38..0x3dc3a], &[0x0c, 0x46]); // mov r4, r1
        assert_eq!(&xip[0x3dc54..0x3dc56], &[0x00, 0xbf]); // nop
        assert_eq!(&xip[0x3dc56..0x3dc58], &[0xec, 0x61]); // str r4, [r5, #0x1c]

        // Null upload_cb -> -22
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(&ota, 0, 0, 0, |_| {}, cap),
            (-22i32) as u32
        );

        // op=0 with null g_part_table -> -2
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(&ota, (UPLOAD_STUB as u32) | 1, 0, 0, |_| {}, cap),
            (-2i32) as u32
        );

        // op=99 missing partition -> -2
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                99,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 500);
                },
                cap,
            ),
            (-2i32) as u32
        );

        // op=10 with null spi_flash dev -> -19
        let cap = Rc::new(RefCell::new(WorkerCapture::default()));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                10,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 500);
                },
                cap,
            ),
            (-19i32) as u32
        );

        // op=10 with flash read error -> -5 and 0 uploads
        let cap = Rc::new(RefCell::new(WorkerCapture {
            read_error: Some(-5),
            ..Default::default()
        }));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                10,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 500);
                    install_fake_flash_dev(uc);
                },
                Rc::clone(&cap),
            ),
            (-5i32) as u32
        );
        assert!(cap.borrow().uploads.is_empty());

        // op=10 with upload abort on chunk 2 -> -4 and stops at 2 uploads
        let cap = Rc::new(RefCell::new(WorkerCapture {
            upload_limit: Some(2),
            ..Default::default()
        }));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                10,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                    write_part_entry(uc, 0, 10, 0x0f, 0x0010_0000, 720);
                    install_fake_flash_dev(uc);
                },
                Rc::clone(&cap),
            ),
            (-4i32) as u32
        );
        assert_eq!(cap.borrow().uploads.len(), 2);

        // op=0 with upload abort on chunk 1 -> -4
        let cap = Rc::new(RefCell::new(WorkerCapture {
            upload_limit: Some(1),
            ..Default::default()
        }));
        assert_eq!(
            run_worker_with_mocks(
                &ota,
                (UPLOAD_STUB as u32) | 1,
                0,
                0,
                |uc| {
                    uc.mem_write(G_PART_TABLE_PTR, &(PART_TABLE_BASE as u32).to_le_bytes())
                        .expect("write g_part_table");
                },
                Rc::clone(&cap),
            ),
            (-4i32) as u32
        );
        assert_eq!(cap.borrow().uploads.len(), 1);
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
            let rust_f = super::recomp::lv_style_get_prop_flags(&s._shared_bus, prop).unwrap();
            assert_eq!(rust_f as u32, uni_f, "prop_flags mismatch for prop=0x{prop:x}");

            let (ok_d, uni_d) = s.call_thumb_fn(p_def, prop as u64, 0, 0);
            assert!(ok_d);
            let rust_d = super::recomp::lv_style_prop_get_default(prop);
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
                let rust_v = super::recomp::lv_obj_get_style_prop(&s._shared_bus, 0, part, prop).unwrap();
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
