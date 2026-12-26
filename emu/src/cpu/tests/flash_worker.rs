use super::*;
use std::path::Path;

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

