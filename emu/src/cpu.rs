use crate::mmio::{describe_addr, MmioState};
use crate::ota::{OtaImage, FLASH_BASE, SRAM_BASE};
use anyhow::{anyhow, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
use unicorn_engine::{RegisterARM, Unicorn};

const FLASH_SIZE: u64 = 4 * 1024 * 1024;
const SRAM_SIZE: u64 = 2 * 1024 * 1024;
const PSRAM_BASE: u64 = 0x3800_0000;
const PSRAM_SIZE: u64 = 8 * 1024 * 1024;
const MMIO_BASE: u64 = 0x4000_0000;
const MMIO_SIZE: u64 = 1024 * 1024;
const SCS_BASE: u64 = 0xe000_0000;
const SCS_SIZE: u64 = 1024 * 1024;
const RETURN_SENTINEL: u64 = 0x103f_fffe;
const LOOP_THRESHOLD: usize = 5_000;

#[derive(Debug)]
pub struct RunReport {
    pub steps: usize,
    pub stop_reason: String,
    pub r0: u32,
    pub r1: u32,
    pub r2: u32,
    pub r3: u32,
    pub sp: u32,
    pub lr: u32,
    pub pc: u32,
    pub loop_pc: Option<(u64, usize)>,
    pub top_reads: Vec<(u64, usize)>,
    pub top_writes: Vec<(u64, usize)>,
    pub recent_mmio: Vec<crate::mmio::MmioAccess>,
}

fn setup_unicorn(ota: &OtaImage) -> Result<(Unicorn<'static, ()>, Rc<RefCell<MmioState>>)> {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS)
        .map_err(|e| anyhow!("failed to create Unicorn ARM Cortex-M4F: {e:?}"))?;

    uc.mem_map(FLASH_BASE, FLASH_SIZE, Prot::READ | Prot::EXEC)
        .map_err(|e| anyhow!("mem_map Flash failed: {e:?}"))?;
    let xip = ota.zephyr_xip_bytes();
    let copy_len = xip.len().min(FLASH_SIZE as usize);
    uc.mem_write(FLASH_BASE, &xip[..copy_len])
        .map_err(|e| anyhow!("mem_write Flash failed: {e:?}"))?;

    uc.mem_map(SRAM_BASE, SRAM_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map SRAM failed: {e:?}"))?;
    uc.mem_map(PSRAM_BASE, PSRAM_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map PSRAM failed: {e:?}"))?;

    let mmio = Rc::new(RefCell::new(MmioState::default()));

    // Actions MMIO 0x4000_0000..0x4010_0000
    let m_r = Rc::clone(&mmio);
    let m_w = Rc::clone(&mmio);
    uc.mmio_map(
        MMIO_BASE,
        MMIO_SIZE,
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize| -> u64 {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            m_r.borrow_mut().read(pc, MMIO_BASE + offset, size)
        }),
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize, value: u64| {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            m_w.borrow_mut().write(pc, MMIO_BASE + offset, size, value);
        }),
    )
    .map_err(|e| anyhow!("mmio_map Actions MMIO failed: {e:?}"))?;

    // ARM Cortex-M4 SCS 0xE000_0000..0xE010_0000
    let s_r = Rc::clone(&mmio);
    let s_w = Rc::clone(&mmio);
    uc.mmio_map(
        SCS_BASE,
        SCS_SIZE,
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize| -> u64 {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            s_r.borrow_mut().read(pc, SCS_BASE + offset, size)
        }),
        Some(move |uc: &mut Unicorn<()>, offset: u64, size: usize, value: u64| {
            let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
            s_w.borrow_mut().write(pc, SCS_BASE + offset, size, value);
        }),
    )
    .map_err(|e| anyhow!("mmio_map SCS failed: {e:?}"))?;

    Ok((uc, mmio))
}

fn execute(
    mut uc: Unicorn<'static, ()>,
    mmio: Rc<RefCell<MmioState>>,
    start_pc: u64,
    end_pc: u64,
    hard_fault_pc: Option<u64>,
    max_steps: usize,
) -> Result<RunReport> {
    let steps = Rc::new(RefCell::new(0usize));
    let pc_hits = Rc::new(RefCell::new(HashMap::<u64, usize>::new()));
    let stop_reason = Rc::new(RefCell::new(String::from("completed")));
    let loop_pc = Rc::new(RefCell::new(None::<(u64, usize)>));

    let s_c = Rc::clone(&steps);
    let h_c = Rc::clone(&pc_hits);
    let r_c = Rc::clone(&stop_reason);
    let l_c = Rc::clone(&loop_pc);

    uc.add_code_hook(0, u64::MAX, move |uc, addr, _size| {
        let mut st = s_c.borrow_mut();
        *st += 1;
        if let Some(hf) = hard_fault_pc {
            if addr == hf {
                *r_c.borrow_mut() = format!("hit HardFault handler @ 0x{addr:08x}");
                let _ = uc.emu_stop();
                return;
            }
        }
        let mut hits = h_c.borrow_mut();
        let count = hits.entry(addr).or_insert(0);
        *count += 1;
        if *count > LOOP_THRESHOLD {
            *l_c.borrow_mut() = Some((addr, *count));
            *r_c.borrow_mut() = format!("polling loop detected @ 0x{addr:08x} ({count} hits)");
            let _ = uc.emu_stop();
            return;
        }
        if *st >= max_steps {
            *r_c.borrow_mut() = format!("reached max_steps ({max_steps})");
            let _ = uc.emu_stop();
        }
    })
    .map_err(|e| anyhow!("add_code_hook failed: {e:?}"))?;

    let emu_res = uc.emu_start(start_pc | 1, end_pc, 0, max_steps);
    if let Err(err) = emu_res {
        let cur_pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
        *stop_reason.borrow_mut() = format!("unicorn error @ 0x{cur_pc:08x}: {err:?}");
    }

    let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
    let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
    let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
    let r3 = uc.reg_read(RegisterARM::R3).unwrap_or(0) as u32;
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0) as u32;
    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;
    let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0) as u32;

    let mm = mmio.borrow();
    let report = RunReport {
        steps: *steps.borrow(),
        stop_reason: stop_reason.borrow().clone(),
        r0,
        r1,
        r2,
        r3,
        sp,
        lr,
        pc,
        loop_pc: *loop_pc.borrow(),
        top_reads: mm.top_reads(10),
        top_writes: mm.top_writes(10),
        recent_mmio: mm.recent.iter().rev().take(8).cloned().rev().collect(),
    };
    Ok(report)
}

pub fn run_boot(ota: &OtaImage, max_steps: usize) -> Result<RunReport> {
    let (mut uc, mmio) = setup_unicorn(ota)?;
    uc.reg_write(RegisterARM::SP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, 0xffff_ffff)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

    let reset = ota.vectors.reset_handler as u64;
    let hf = (ota.vectors.hard_fault & !1) as u64;
    execute(uc, mmio, reset, 0xffff_fffe, Some(hf), max_steps)
}

pub fn run_function(ota: &OtaImage, addr: u64, args: &[u32], max_steps: usize) -> Result<RunReport> {
    let (mut uc, mmio) = setup_unicorn(ota)?;
    uc.reg_write(RegisterARM::SP, 0x2ff7_8000)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, RETURN_SENTINEL | 1)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

    let arg_regs = [RegisterARM::R0, RegisterARM::R1, RegisterARM::R2, RegisterARM::R3];
    for (i, &val) in args.iter().take(4).enumerate() {
        uc.reg_write(arg_regs[i], val as u64)
            .map_err(|e| anyhow!("reg_write R{i} failed: {e:?}"))?;
    }

    let hf = (ota.vectors.hard_fault & !1) as u64;
    execute(uc, mmio, addr, RETURN_SENTINEL, Some(hf), max_steps)
}

pub fn print_report(report: &RunReport) {
    println!("  Steps:       {}", report.steps);
    println!("  Stop reason: {}", report.stop_reason);
    println!(
        "  Regs:        R0=0x{:08x} R1=0x{:08x} R2=0x{:08x} R3=0x{:08x}",
        report.r0, report.r1, report.r2, report.r3
    );
    println!(
        "               SP=0x{:08x} LR=0x{:08x} PC=0x{:08x}",
        report.sp, report.lr, report.pc
    );
    if let Some((pc, count)) = report.loop_pc {
        println!("  Loop PC:     0x{pc:08x} ({count} iterations)");
    }
    if !report.top_reads.is_empty() {
        println!("  Top MMIO reads:");
        for (addr, cnt) in &report.top_reads {
            println!("    0x{addr:08x} ({cnt:5}x)  {}", describe_addr(*addr));
        }
    }
    if !report.top_writes.is_empty() {
        println!("  Top MMIO writes:");
        for (addr, cnt) in &report.top_writes {
            println!("    0x{addr:08x} ({cnt:5}x)  {}", describe_addr(*addr));
        }
    }
    if !report.recent_mmio.is_empty() {
        println!("  Last {} MMIO accesses:", report.recent_mmio.len());
        for a in &report.recent_mmio {
            let op = if a.is_write { "W" } else { "R" };
            println!(
                "    [{op}{}] pc=0x{:08x} addr=0x{:08x} val=0x{:08x}  {}",
                a.size,
                a.pc,
                a.addr,
                a.value,
                describe_addr(a.addr)
            );
        }
    }
}
