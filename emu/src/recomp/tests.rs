use super::cpu::{CpuState, EXIT_RETURN, FLASH_BASE, PSRAM_BASE, PSRAM_SIZE, SRAM_BASE, SRAM_SIZE};
use super::emit::{discover_cfg, emit_rust_module};
use super::thumb::decode;
use crate::ota::OtaImage;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CString};
use std::path::Path;
use std::process::Command;
use std::time::Instant;
use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
use unicorn_engine::{RegisterARM, Unicorn};

extern "C" {
    fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> i32;
}

const RTLD_NOW: i32 = 2;

struct DynRecomp {
    handle: *mut c_void,
    run: extern "C" fn(&mut CpuState) -> u32,
}

impl DynRecomp {
    fn compile_and_load(rust_src: &str, tag: &str) -> Self {
        let dir = Path::new("/tmp/opencode");
        let _ = std::fs::create_dir_all(dir);
        let rs_path = dir.join(format!("krono_recomp_{tag}.rs"));
        let so_path = dir.join(format!("libkrono_recomp_{tag}.so"));
        std::fs::write(&rs_path, rust_src).expect("write generated rust");
        let out = Command::new("rustc")
            .args([
                "--edition=2021",
                "--crate-type=cdylib",
                "-O",
                rs_path.to_str().unwrap(),
                "-o",
                so_path.to_str().unwrap(),
            ])
            .output()
            .expect("invoke rustc");
        assert!(
            out.status.success(),
            "rustc failed compiling lifted module:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let c_path = CString::new(so_path.to_str().unwrap()).unwrap();
        let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW) };
        assert!(!handle.is_null(), "dlopen failed for {}", so_path.display());
        let sym = unsafe { dlsym(handle, b"krono_recomp_run\0".as_ptr() as *const c_char) };
        assert!(!sym.is_null(), "dlsym(krono_recomp_run) failed");
        let run: extern "C" fn(&mut CpuState) -> u32 = unsafe { std::mem::transmute(sym) };
        Self { handle, run }
    }
}

impl Drop for DynRecomp {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                dlclose(self.handle);
            }
        }
    }
}

#[test]
fn recomp_aot_lifts_real_v106_functions_matches_unicorn_and_benchmarks() {
    let ota_path = Path::new(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../input/firmware/v1.0.6/cps02_bymm01_v1.0.6_2025102410.ota"),
    );
    if !ota_path.exists() {
        return;
    }
    let ota = OtaImage::from_file(ota_path).expect("load v1.0.6 ota");
    let xip = ota.zephyr_xip_bytes();

    // 1. Discover real CFG across LVGL style & helper hot functions (plus full transitive callees).
    let entries: &[u32] = &[
        0x1005_8d9c, // style group idx
        0x1005_f296, // style prop flag test
        0x1006_5614, // lv_style_get_prop_flags
        0x100d_c3b0, // lv_style_prop_get_default
        0x100e_f732, // lv_style_get_prop
        0x100f_3174, // lv_obj_get_style_prop
        0x100f_8168, // lv_obj_get_parent
    ];
    let (insns, funcs) = discover_cfg(xip, FLASH_BASE, FLASH_BASE + 0x001c_0000, entries);
    let (big_insns, big_funcs) = discover_cfg(
        xip,
        FLASH_BASE,
        FLASH_BASE + 0x001c_0000,
        &[
            0x1008_1030, // lvgl_task_handler
            0x1007_da10, // ui_vsync_cb
            0x100f_4510, // go_home
            0x100d_2100, // open_app_list
            0x100e_0f48, // open_workouts
            0x100f_3174, // lv_obj_get_style_prop
            0x100d_3800, // text wrap
            0x100e_b618, // layout helper
        ],
    );
    let mut big_undec: BTreeMap<u32, u32> = BTreeMap::new();
    for (&pc, insn) in &big_insns {
        let next = pc + insn.len as u32;
        if !big_insns.contains_key(&next) && !matches!(insn.kind,
            super::thumb::InsnKind::B { .. } | super::thumb::InsnKind::Bx { .. } |
            super::thumb::InsnKind::TableBranch { .. } | super::thumb::InsnKind::Wfi |
            super::thumb::InsnKind::Svc { .. }
        ) && !matches!(insn.kind, super::thumb::InsnKind::Pop { regs } | super::thumb::InsnKind::Ldm { regs, .. } if (regs & (1 << 15)) != 0)
        {
            if next >= FLASH_BASE && next < FLASH_BASE + 0x001c_0000 {
                let off = (next - FLASH_BASE) as usize;
                if off + 4 <= xip.len() {
                    if let Err(raw) = decode(next, &xip[off..off + 4]) {
                        big_undec.insert(next, raw);
                    }
                }
            }
        }
    }
    eprintln!(
        "[RECOMP-BIG] funcs={} insns={} undec_fallthrough={}",
        big_funcs.len(),
        big_insns.len(),
        big_undec.len()
    );
    if !big_undec.is_empty() {
        eprintln!(
            "[RECOMP-BIG-UNDEC] {:?}",
            big_undec
                .iter()
                .take(20)
                .map(|(k, v)| format!("0x{k:08x}:0x{v:x}"))
                .collect::<Vec<_>>()
        );
    }
    if std::env::var_os("KRONO_BUILD_AOT").is_some() {
        let big_src = emit_rust_module(&big_insns, 0x103f_fffe);
        let t_big = Instant::now();
        let rs_big = Path::new("/tmp/opencode/krono_recomp_p2_big.rs");
        let so_big = Path::new("/tmp/opencode/libkrono_recomp_p2_big.so");
        std::fs::write(rs_big, &big_src).expect("write big rs");
        let st_big = Command::new("rustc")
            .args([
                "--edition=2021",
                "--crate-type=cdylib",
                "-C",
                "opt-level=2",
                "-C",
                "codegen-units=8",
                rs_big.to_str().unwrap(),
                "-o",
                so_big.to_str().unwrap(),
            ])
            .status()
            .expect("invoke rustc");
        assert!(st_big.success(), "rustc failed on big module");
        eprintln!(
            "[RECOMP-BIG-BUILD] {} funcs / {} insns / {} lines compiled in {:.0}ms",
            big_funcs.len(),
            big_insns.len(),
            big_src.lines().count(),
            t_big.elapsed().as_secs_f64() * 1000.0
        );
    }
    let mut undecoded: BTreeMap<u32, u32> = BTreeMap::new();
    for (&pc, insn) in &insns {
        let next = pc + insn.len as u32;
        if let super::thumb::InsnKind::B { target }
        | super::thumb::InsnKind::BCond { target, .. }
        | super::thumb::InsnKind::Bl { target } = insn.kind
        {
            if !insns.contains_key(&target) && target >= FLASH_BASE && target < FLASH_BASE + 0x001c_0000 {
                let off = (target - FLASH_BASE) as usize;
                if off + 4 <= xip.len() {
                    if let Err(raw) = decode(target, &xip[off..off + 4]) {
                        undecoded.insert(target, raw);
                    }
                }
            }
        }
        let _ = next;
    }
    eprintln!(
        "[RECOMP-CFG] entries={} funcs={} insns={} undecoded_targets={}",
        entries.len(),
        funcs.len(),
        insns.len(),
        undecoded.len()
    );
    if !undecoded.is_empty() {
        eprintln!(
            "[RECOMP-UNDEC] {:?}",
            undecoded
                .iter()
                .take(15)
                .map(|(k, v)| format!("0x{k:08x}:0x{v:x}"))
                .collect::<Vec<_>>()
        );
    }

    // 2. Emit pure Rust & compile via rustc -O to native x86_64 code.
    let sentinel: u32 = 0x103f_fffe;
    let src = emit_rust_module(&insns, sentinel);
    let t_compile = Instant::now();
    let module = DynRecomp::compile_and_load(&src, "p2_poc");
    eprintln!(
        "[RECOMP-BUILD] {} lines compiled in {:.0}ms",
        src.lines().count(),
        t_compile.elapsed().as_secs_f64() * 1000.0
    );

    // 3. Allocate SRAM/PSRAM + Unicorn mirror for exact differential verification.
    let mut sram = vec![0u8; SRAM_SIZE as usize];
    let mut psram = vec![0u8; PSRAM_SIZE as usize];
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS).expect("unicorn");
    uc.mem_map(FLASH_BASE as u64, 4 * 1024 * 1024, Prot::READ | Prot::EXEC).unwrap();
    uc.mem_write(FLASH_BASE as u64, xip).unwrap();
    uc.mem_map(SRAM_BASE as u64, SRAM_SIZE as u64, Prot::ALL).unwrap();
    uc.mem_map(PSRAM_BASE as u64, PSRAM_SIZE as u64, Prot::ALL).unwrap();

    let sp_init = SRAM_BASE + 0x10_0000;
    let mut cpu = CpuState {
        r: [0; 16],
        n: 0, z: 0, c: 0, v: 0,
        primask: 0, basepri: 0, control: 0,
        msp: sp_init, psp: sp_init,
        it_state: 0,
        steps: 0,
        budget: 100_000,
        exit_reason: 0,
        fault_addr: 0,
        sram: sram.as_mut_ptr(),
        psram: psram.as_mut_ptr(),
        flash: xip.as_ptr(),
        flash_len: xip.len(),
        nor: std::ptr::null(),
        nor_len: 0,
        host_ctx: std::ptr::null_mut(),
        mmio_read: None,
        mmio_write: None,
        s: [0; 32],
        ipsr: 0,
    };

    // Differentially test lv_style_get_prop_flags, lv_style_prop_get_default, and 0x1005_8d9c across 0..=0x78 + 0xffff!
    for &fn_addr in &[0x1005_8d9c_u32, 0x1006_5614_u32, 0x100d_c3b0_u32] {
        for prop in (0u32..=0x78).chain(std::iter::once(0xffff)) {
            cpu.r = [0; 16];
            cpu.r[0] = prop;
            cpu.r[13] = sp_init;
            cpu.r[14] = sentinel | 1;
            cpu.r[15] = fn_addr | 1;
            cpu.steps = 0;
            cpu.budget = 10_000;
            cpu.exit_reason = 0;
            let rc = (module.run)(&mut cpu);
            assert_eq!(rc, EXIT_RETURN, "recomp exit={rc} at pc=0x{:08x} for fn=0x{fn_addr:08x} prop=0x{prop:x}", cpu.r[15]);

            uc.reg_write(RegisterARM::R0, prop as u64).unwrap();
            uc.reg_write(RegisterARM::SP, sp_init as u64).unwrap();
            uc.reg_write(RegisterARM::LR, (sentinel | 1) as u64).unwrap();
            uc.emu_start((fn_addr | 1) as u64, sentinel as u64, 0, 10_000).unwrap();
            let uni_r0 = uc.reg_read(RegisterARM::R0).unwrap() as u32;
            assert_eq!(
                cpu.r[0], uni_r0,
                "DIFF MISMATCH fn=0x{fn_addr:08x} prop=0x{prop:x}: rust=0x{:08x} unicorn=0x{uni_r0:08x}",
                cpu.r[0]
            );
        }
    }

    // 4. Differentially test lv_style_get_prop + lv_obj_get_style_prop on synthetic inline, packed, and multi styles!
    let style_addr = SRAM_BASE + 0x2000;
    let out_addr = SRAM_BASE + 0x2100;
    // Inline style: prop_cnt=1, prop1=0x0025 (bg_opa), value=0xabcdef01
    let mut inline_style = [0u8; 8];
    inline_style[0..4].copy_from_slice(&0xabcd_ef01u32.to_le_bytes());
    inline_style[4..6].copy_from_slice(&0x0025u16.to_le_bytes());
    inline_style[6] = 0x04; // group bit
    inline_style[7] = 0x01; // prop_cnt = 1
    sram[0x2000..0x2008].copy_from_slice(&inline_style);
    uc.mem_write(style_addr as u64, &inline_style).unwrap();

    for prop in [0x01u32, 0x25, 0x33, 0x57] {
        cpu.r = [0; 16];
        cpu.r[0] = style_addr;
        cpu.r[1] = prop;
        cpu.r[2] = out_addr;
        cpu.r[13] = sp_init;
        cpu.r[14] = sentinel | 1;
        cpu.r[15] = 0x100e_f732 | 1;
        cpu.steps = 0;
        cpu.budget = 10_000;
        let rc = (module.run)(&mut cpu);
        assert_eq!(rc, EXIT_RETURN, "style_get_prop exit={rc} pc=0x{:08x}", cpu.r[15]);
        let rust_out = u32::from_le_bytes(sram[0x2100..0x2104].try_into().unwrap());

        uc.reg_write(RegisterARM::R0, style_addr as u64).unwrap();
        uc.reg_write(RegisterARM::R1, prop as u64).unwrap();
        uc.reg_write(RegisterARM::R2, out_addr as u64).unwrap();
        uc.reg_write(RegisterARM::SP, sp_init as u64).unwrap();
        uc.reg_write(RegisterARM::LR, (sentinel | 1) as u64).unwrap();
        uc.emu_start(0x100e_f733, sentinel as u64, 0, 10_000).unwrap();
        let uni_r0 = uc.reg_read(RegisterARM::R0).unwrap() as u32;
        let mut uni_out_b = [0u8; 4];
        uc.mem_read(out_addr as u64, &mut uni_out_b).unwrap();
        assert_eq!(cpu.r[0], uni_r0, "style_get_prop r0 mismatch prop=0x{prop:x}");
        if uni_r0 == 1 {
            assert_eq!(rust_out, u32::from_le_bytes(uni_out_b), "style_get_prop out mismatch prop=0x{prop:x}");
        }
    }

    // 5. Real speed comparison: 20,000 calls to lifted v1.0.6 `lv_style_prop_get_default` (real tbb switch!) vs Unicorn.
    let iters = 20_000u32;
    let mut rust_steps = 0u64;
    let t_rust = Instant::now();
    for i in 0..iters {
        cpu.r[0] = i & 0x70;
        cpu.r[13] = sp_init;
        cpu.r[14] = sentinel | 1;
        cpu.r[15] = 0x100d_c3b0 | 1;
        cpu.steps = 0;
        cpu.budget = 10_000;
        let _ = (module.run)(&mut cpu);
        rust_steps += cpu.steps;
    }
    let d_rust = t_rust.elapsed().as_secs_f64();

    let t_uni = Instant::now();
    for i in 0..iters {
        uc.reg_write(RegisterARM::R0, (i & 0x70) as u64).unwrap();
        uc.reg_write(RegisterARM::SP, sp_init as u64).unwrap();
        uc.reg_write(RegisterARM::LR, (sentinel | 1) as u64).unwrap();
        uc.emu_start(0x100d_c3b1, sentinel as u64, 0, 10_000).unwrap();
    }
    let d_uni = t_uni.elapsed().as_secs_f64();
    eprintln!(
        "[RECOMP-SPEED] 20K calls to real v1.0.6 lv_style_prop_get_default (TBB): Rust AOT={:.3}ms ({:.1} MIPS) | Unicorn={:.2}ms | speedup={:.1}x",
        d_rust * 1000.0,
        (rust_steps as f64 / d_rust) / 1e6,
        d_uni * 1000.0,
        d_uni / d_rust.max(1e-9),
    );
}

#[test]
fn vpush_vpop_emit_and_round_trip_d8() {
    let code: [u8; 10] = [
        0x2d, 0xed, 0x02, 0x8b, // vpush {d8}  -> pushes S16, S17 (8 bytes)
        0xbd, 0xec, 0x02, 0x8b, // vpop  {d8}  -> pops S16, S17 (8 bytes)
        0x70, 0x47,             // bx lr
    ];
    let base = FLASH_BASE;
    let sentinel = 0x1fff_f000u32;
    let hooks = std::collections::BTreeSet::new();
    let engine = crate::recomp::runtime::AotEngine::build_multi_cached(
        &[(base, base + code.len() as u32, &code)],
        &[base],
        &hooks,
        sentinel,
        "vpush_vpop_d8_test",
        None,
    )
    .expect("compile vpush/vpop snippet");

    let mut sram = vec![0u8; 0x2000];
    let mut psram = vec![0u8; 0x1000];
    let sp_init = SRAM_BASE + 0x1000;
    let mut cpu = CpuState {
        r: [0; 16],
        n: 0, z: 0, c: 0, v: 0,
        primask: 0, basepri: 0, control: 0,
        msp: sp_init, psp: sp_init,
        it_state: 0,
        steps: 0, budget: 100, exit_reason: 0, fault_addr: 0,
        sram: sram.as_mut_ptr(),
        psram: psram.as_mut_ptr(),
        flash: code.as_ptr(),
        flash_len: code.len(),
        nor: std::ptr::null(),
        nor_len: 0,
        host_ctx: std::ptr::null_mut(),
        mmio_read: None,
        mmio_write: None,
        s: [0; 32],
        ipsr: 0,
    };
    cpu.r[13] = sp_init;
    cpu.r[14] = sentinel | 1;
    cpu.r[15] = base;
    cpu.s[16] = 0x1122_3344;
    cpu.s[17] = 0x5566_7788;

    let (rc, ran) = engine.run_raw(&mut cpu, 100);
    assert_eq!(rc, EXIT_RETURN);
    assert_eq!(ran, 3);
    assert_eq!(cpu.r[13], sp_init);
    assert_eq!(cpu.s[16], 0x1122_3344);
    assert_eq!(cpu.s[17], 0x5566_7788);
    // Verify little-endian stack frame written by vpush {d8}: S16 at [sp-8], S17 at [sp-4].
    assert_eq!(u32::from_le_bytes(sram[0x0ff8..0x0ffc].try_into().unwrap()), 0x1122_3344);
    assert_eq!(u32::from_le_bytes(sram[0x0ffc..0x1000].try_into().unwrap()), 0x5566_7788);
}

#[test]
fn mid_block_entry_becomes_leader_in_emit() {
    // movs r0, #1 (2B); movs r0, #2 (2B); bx lr (2B)
    let code: [u8; 6] = [0x01, 0x20, 0x02, 0x20, 0x70, 0x47];
    let base = FLASH_BASE;
    let mid = base + 2; // inside contiguous block!
    let sentinel = 0x1fff_f000u32;
    let hooks = std::collections::BTreeSet::new();
    let engine = crate::recomp::runtime::AotEngine::build_multi_cached(
        &[(base, base + code.len() as u32, &code)],
        &[base, mid],
        &hooks,
        sentinel,
        "mid_block_leader_test",
        None,
    )
    .expect("compile mid-block leader snippet");

    let mut sram = vec![0u8; 0x1000];
    let mut psram = vec![0u8; 0x1000];
    let mut cpu = CpuState {
        r: [0; 16],
        n: 0, z: 0, c: 0, v: 0,
        primask: 0, basepri: 0, control: 0,
        msp: SRAM_BASE + 0x800, psp: SRAM_BASE + 0x800,
        it_state: 0,
        steps: 0, budget: 100, exit_reason: 0, fault_addr: 0,
        sram: sram.as_mut_ptr(),
        psram: psram.as_mut_ptr(),
        flash: code.as_ptr(),
        flash_len: code.len(),
        nor: std::ptr::null(),
        nor_len: 0,
        host_ctx: std::ptr::null_mut(),
        mmio_read: None,
        mmio_write: None,
        s: [0; 32],
        ipsr: 0,
    };
    cpu.r[14] = sentinel | 1;
    cpu.r[15] = mid;
    let (rc, ran) = engine.run_raw(&mut cpu, 100);
    assert_eq!(rc, EXIT_RETURN);
    assert_eq!(ran, 2);
    assert_eq!(cpu.r[0], 2);
}

#[test]
fn vstmia_vldmia_msr_psp_and_vmsr_fpscr_emit_and_run() {
    let code: [u8; 18] = [
        0x80, 0xec, 0x10, 0x8a, // vstmia r0, {s16..s31}
        0x90, 0xec, 0x10, 0x8a, // vldmia r0, {s16..s31}
        0xe1, 0xee, 0x10, 0x3a, // vmsr   fpscr, r3
        0x8c, 0xf3, 0x09, 0x88, // msr    psp, r12
        0x70, 0x47,             // bx     lr
    ];
    let base = FLASH_BASE;
    let sentinel = 0x1fff_f000u32;
    let hooks = std::collections::BTreeSet::new();
    let engine = crate::recomp::runtime::AotEngine::build_multi_cached(
        &[(base, base + code.len() as u32, &code)],
        &[base],
        &hooks,
        sentinel,
        "pendsv_insns_test",
        None,
    )
    .expect("compile pendsv insns snippet");

    let mut sram = vec![0u8; 0x2000];
    let mut psram = vec![0u8; 0x1000];
    let mut cpu = CpuState {
        r: [0; 16],
        n: 0, z: 0, c: 0, v: 0,
        primask: 0, basepri: 0, control: 0, // MSP active
        msp: SRAM_BASE + 0x1800,
        psp: SRAM_BASE + 0x1000,
        it_state: 0,
        steps: 0, budget: 100, exit_reason: 0, fault_addr: 0,
        sram: sram.as_mut_ptr(),
        psram: psram.as_mut_ptr(),
        flash: code.as_ptr(),
        flash_len: code.len(),
        nor: std::ptr::null(),
        nor_len: 0,
        host_ctx: std::ptr::null_mut(),
        mmio_read: None,
        mmio_write: None,
        s: [0; 32],
        ipsr: 0,
    };
    cpu.r[0] = SRAM_BASE + 0x0200;
    cpu.r[12] = SRAM_BASE + 0x1400;
    cpu.r[13] = cpu.msp;
    cpu.r[14] = sentinel | 1;
    cpu.r[15] = base;
    for k in 0..16u32 {
        cpu.s[16 + k as usize] = 0xabcd_0000 | k;
    }

    let (rc, ran) = engine.run_raw(&mut cpu, 100);
    assert_eq!(rc, EXIT_RETURN);
    assert_eq!(ran, 5);
    assert_eq!(cpu.psp, SRAM_BASE + 0x1400);
    assert_eq!(cpu.r[13], cpu.msp); // CONTROL[1]==0 -> active SP stays MSP!
    for k in 0..16u32 {
        let off = 0x0200 + (k as usize) * 4;
        assert_eq!(u32::from_le_bytes(sram[off..off + 4].try_into().unwrap()), 0xabcd_0000 | k);
        assert_eq!(cpu.s[16 + k as usize], 0xabcd_0000 | k);
    }
}

#[test]
fn mrs_ipsr_and_xpsr_reflect_cpu_ipsr() {
    // mrs r0, ipsr (0xf3ef 0x8005); mrs r1, xpsr (0xf3ef 0x8103); bx lr
    let code: [u8; 10] = [
        0xef, 0xf3, 0x05, 0x80,
        0xef, 0xf3, 0x03, 0x81,
        0x70, 0x47,
    ];
    let base = FLASH_BASE;
    let sentinel = 0x1fff_f000u32;
    let hooks = std::collections::BTreeSet::new();
    let engine = crate::recomp::runtime::AotEngine::build_multi_cached(
        &[(base, base + code.len() as u32, &code)],
        &[base],
        &hooks,
        sentinel,
        "mrs_ipsr_test",
        None,
    )
    .expect("compile mrs ipsr snippet");

    let mut sram = vec![0u8; 0x1000];
    let mut psram = vec![0u8; 0x1000];
    let mut cpu = CpuState {
        r: [0; 16],
        n: 0, z: 1, c: 0, v: 0,
        primask: 0, basepri: 0, control: 0,
        msp: SRAM_BASE + 0x800, psp: SRAM_BASE + 0x800,
        it_state: 0,
        steps: 0, budget: 100, exit_reason: 0, fault_addr: 0,
        sram: sram.as_mut_ptr(),
        psram: psram.as_mut_ptr(),
        flash: code.as_ptr(),
        flash_len: code.len(),
        nor: std::ptr::null(),
        nor_len: 0,
        host_ctx: std::ptr::null_mut(),
        mmio_read: None,
        mmio_write: None,
        s: [0; 32],
        ipsr: 65, // IRQ 49 (de_acts)
    };
    cpu.r[14] = sentinel | 1;
    cpu.r[15] = base;

    let (rc, ran) = engine.run_raw(&mut cpu, 100);
    assert_eq!(rc, EXIT_RETURN);
    assert_eq!(ran, 3);
    assert_eq!(cpu.r[0], 65);
    assert_eq!(cpu.r[1], (1 << 30) | (1 << 24) | 65);
}
