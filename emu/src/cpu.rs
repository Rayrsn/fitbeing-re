use crate::flash::{Slot, VirtualFlash};
use crate::mmio::{describe_addr, MmioAccess, MmioState};
use crate::ota::{OtaImage, FLASH_BASE, SRAM_BASE, VTOR_ADDR};
use crate::rom::{handle_rom_stub, install_virtual_rom, ROM_STUB_BASE, ROM_STUB_END};
use anyhow::{anyhow, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use unicorn_engine::unicorn_const::{Arch, Mode, Prot};
use unicorn_engine::{RegisterARM, Unicorn};

const ALIAS1_BASE: u64 = 0x0100_0000;
const ALIAS1_SIZE: u64 = 1024 * 1024;
const FLASH_SIZE: u64 = 4 * 1024 * 1024;
const SRAM_SIZE: u64 = 2 * 1024 * 1024;
const PSRAM_BASE: u64 = 0x3800_0000;
const PSRAM_SIZE: u64 = 8 * 1024 * 1024;
const MMIO_BASE: u64 = 0x4000_0000;
const MMIO_SIZE: u64 = 1024 * 1024;
const SCS_BASE: u64 = 0xe000_0000;
const SCS_SIZE: u64 = 1024 * 1024;
const RETURN_SENTINEL: u64 = 0x103f_fffe;
const MMIO_POLL_THRESHOLD: usize = 5_000;
const CPU_SPIN_THRESHOLD: usize = 500_000;
const MAX_LOGS: usize = 300;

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
    pub rom_calls: Vec<String>,
    pub auto_unblocks: Vec<String>,
    pub top_reads: Vec<(u64, usize)>,
    pub top_writes: Vec<(u64, usize)>,
    pub recent_mmio: Vec<MmioAccess>,
}

#[derive(Default)]
struct HookState {
    burst_steps: usize,
    burst_limit: usize,
    hard_fault_pc: Option<u64>,
    pc_hits: HashMap<u64, (usize, usize)>,
    stop_reason: Option<String>,
    loop_pc: Option<(u64, usize)>,
    rom_calls: Vec<String>,
}

fn setup_unicorn(ota: &OtaImage) -> Result<(Unicorn<'static, ()>, Rc<RefCell<MmioState>>)> {
    let mut uc = Unicorn::new(Arch::ARM, Mode::THUMB | Mode::MCLASS)
        .map_err(|e| anyhow!("failed to create Unicorn ARM Cortex-M4F: {e:?}"))?;

    let xip = ota.zephyr_xip_bytes();

    // Primary Flash XIP mapping: file offset 0x006c -> 0x1000_0000 (VTOR at 0x1000_0200)
    uc.mem_map(FLASH_BASE, FLASH_SIZE, Prot::READ | Prot::EXEC)
        .map_err(|e| anyhow!("mem_map Flash failed: {e:?}"))?;
    let copy_len = xip.len().min(FLASH_SIZE as usize);
    uc.mem_write(FLASH_BASE, &xip[..copy_len])
        .map_err(|e| anyhow!("mem_write Flash failed: {e:?}"))?;

    // Virtual ATS3085S Mask ROM at 0x0000_0000 (function table @ 0x0000_7000, stubs @ 0x0000_8000)
    install_virtual_rom(&mut uc)?;

    // Low alias of Flash XIP vector/ROM area for early boot accesses prior to VTOR relocation
    uc.mem_map(ALIAS1_BASE, ALIAS1_SIZE, Prot::READ | Prot::EXEC)
        .map_err(|e| anyhow!("mem_map alias 0x0100_0000 failed: {e:?}"))?;
    let a1_len = xip.len().min(ALIAS1_SIZE as usize);
    uc.mem_write(ALIAS1_BASE, &xip[..a1_len])
        .map_err(|e| anyhow!("mem_write alias 0x0100_0000 failed: {e:?}"))?;

    uc.mem_map(SRAM_BASE, SRAM_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map SRAM failed: {e:?}"))?;
    uc.mem_map(PSRAM_BASE, PSRAM_SIZE, Prot::ALL)
        .map_err(|e| anyhow!("mem_map PSRAM failed: {e:?}"))?;

    let mmio = Rc::new(RefCell::new(MmioState::new()));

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

fn attach_code_hook(
    uc: &mut Unicorn<'static, ()>,
    state: Rc<RefCell<HookState>>,
    mmio: Rc<RefCell<MmioState>>,
) -> Result<()> {
    uc.add_code_hook(0, u64::MAX, move |uc, addr, _size| {
        if (ROM_STUB_BASE..ROM_STUB_END).contains(&addr) && (addr - ROM_STUB_BASE) % 4 == 0 {
            let msg = handle_rom_stub(uc, addr);
            state.borrow_mut().rom_calls.push(msg);
        }

        let mut st = state.borrow_mut();
        st.burst_steps += 1;

        if let Some(hf) = st.hard_fault_pc {
            if addr == hf {
                st.stop_reason = Some(format!("hit HardFault handler @ 0x{addr:08x}"));
                let _ = uc.emu_stop();
                return;
            }
        }

        let cur_mmio_reads = mmio.borrow().total_reads;
        let (count, mmio_reads_at_first_hit) = {
            let entry = st.pc_hits.entry(addr).or_insert((0, cur_mmio_reads));
            entry.0 += 1;
            *entry
        };
        if count > MMIO_POLL_THRESHOLD && cur_mmio_reads > mmio_reads_at_first_hit {
            st.loop_pc = Some((addr, count));
            st.stop_reason = Some(format!("MMIO polling loop detected @ 0x{addr:08x} ({count} hits)"));
            let _ = uc.emu_stop();
            return;
        }
        if count > CPU_SPIN_THRESHOLD {
            st.loop_pc = Some((addr, count));
            st.stop_reason = Some(format!("CPU spin loop detected @ 0x{addr:08x} ({count} hits)"));
            let _ = uc.emu_stop();
            return;
        }

        if st.burst_steps >= st.burst_limit {
            let _ = uc.emu_stop();
        }
    })
    .map_err(|e| anyhow!("add_code_hook failed: {e:?}"))?;
    Ok(())
}

pub struct EmulatorSession {
    pub ota: OtaImage,
    pub flash: VirtualFlash,
    pub staged_slot: Option<Slot>,
    pub boot_checks: Vec<(&'static str, bool, String)>,
    pub boot_ok: bool,
    pub total_steps: usize,
    pub pc: u64,
    pub stop_reason: Option<String>,
    pub loop_pc: Option<(u64, usize)>,
    pub running: bool,
    pub logs: Vec<String>,
    uc: Unicorn<'static, ()>,
    mmio: Rc<RefCell<MmioState>>,
    hook_state: Rc<RefCell<HookState>>,
    last_logged_mmio: usize,
}

impl EmulatorSession {
    pub fn new(ota: OtaImage) -> Result<Self> {
        let (boot_ok, boot_checks) = ota.verify();
        let mut flash = VirtualFlash::default_btalk3_gps();
        let mut logs = Vec::new();
        logs.push(format!(
            "[BOOT] Loaded OTA image ({} bytes, dev_id={} / 0x{:04x})",
            ota.raw.len(),
            ota.dev_id,
            ota.dev_id
        ));
        logs.push(format!(
            "[BOOT] Outer magic=0x{:08x}, CRC-32 header=0x{:08x} computed=0x{:08x}",
            ota.magic, ota.header_crc, ota.computed_crc
        ));
        let staged_slot = match flash.stage_ota(&ota) {
            Ok(slot) => {
                logs.push(format!("[FLASH] Staged zephyr.bin to {:?} (active={:?})", slot, flash.active_slot));
                Some(slot)
            }
            Err(e) => {
                logs.push(format!("[FLASH] REJECTED: {e}"));
                None
            }
        };

        let (mut uc, mmio) = setup_unicorn(&ota)?;
        uc.reg_write(RegisterARM::SP, ota.vectors.initial_sp as u64)
            .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
        uc.reg_write(RegisterARM::LR, 0xffff_ffff)
            .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

        let reset = ota.vectors.reset_handler as u64;
        let hf = (ota.vectors.hard_fault & !1) as u64;
        let hook_state = Rc::new(RefCell::new(HookState {
            hard_fault_pc: Some(hf),
            ..Default::default()
        }));
        attach_code_hook(&mut uc, Rc::clone(&hook_state), Rc::clone(&mmio))?;

        logs.push(format!(
            "[CPU] XIP mapped 0x{:08x}..0x{:08x} (file+0x006c), VTOR=0x{:08x}",
            FLASH_BASE,
            FLASH_BASE + ota.zephyr_xip_bytes().len().min(FLASH_SIZE as usize) as u64,
            VTOR_ADDR
        ));
        logs.push(format!(
            "[CPU] Ready at Reset_Handler=0x{:08x}, SP=0x{:08x}",
            reset, ota.vectors.initial_sp
        ));

        Ok(Self {
            ota,
            flash,
            staged_slot,
            boot_checks,
            boot_ok,
            total_steps: 0,
            pc: reset,
            stop_reason: None,
            loop_pc: None,
            running: false,
            logs,
            uc,
            mmio,
            hook_state,
            last_logged_mmio: 0,
        })
    }

    fn push_log(&mut self, line: String) {
        if self.logs.len() >= MAX_LOGS {
            self.logs.remove(0);
        }
        self.logs.push(line);
    }

    pub fn step_n(&mut self, max_steps: usize) -> Result<()> {
        if max_steps == 0 || !self.boot_ok {
            return Ok(());
        }
        if self.stop_reason.is_some() {
            self.running = false;
            return Ok(());
        }

        {
            let mut st = self.hook_state.borrow_mut();
            st.burst_steps = 0;
            st.burst_limit = max_steps;
            st.stop_reason = None;
            st.loop_pc = None;
        }

        let start_pc = self.pc | 1;
        let emu_res = self.uc.emu_start(start_pc, 0xffff_fffe, 0, max_steps);

        let cur_pc = self.uc.reg_read(RegisterARM::PC).unwrap_or(self.pc);
        self.pc = cur_pc;

        let (burst_steps, hook_stop, hook_loop, rom_calls) = {
            let mut st = self.hook_state.borrow_mut();
            let calls = std::mem::take(&mut st.rom_calls);
            (st.burst_steps, st.stop_reason.clone(), st.loop_pc, calls)
        };
        self.total_steps += burst_steps;

        for line in rom_calls {
            self.push_log(line);
        }

        let auto_events: Vec<String> = std::mem::take(&mut self.mmio.borrow_mut().auto_events);
        for line in auto_events {
            self.push_log(line);
        }

        if let Some(reason) = hook_stop {
            self.stop_reason = Some(reason.clone());
            self.loop_pc = hook_loop;
            self.running = false;
            self.push_log(format!("[HALT] {reason} (step {})", self.total_steps));
        } else if let Err(err) = emu_res {
            let msg = format!("unicorn error @ 0x{cur_pc:08x}: {err:?}");
            self.stop_reason = Some(msg.clone());
            self.running = false;
            self.push_log(format!("[FAULT] {msg} (step {})", self.total_steps));
        }

        // Surface new MMIO accesses in the console log
        let recent_snapshot: Vec<MmioAccess> = {
            let mm = self.mmio.borrow();
            let total_seen = mm.recent.len();
            if total_seen > 0 {
                let take_n = (total_seen.saturating_sub(self.last_logged_mmio)).min(4);
                let items = mm.recent[total_seen - take_n..].to_vec();
                self.last_logged_mmio = total_seen;
                items
            } else {
                Vec::new()
            }
        };
        for a in recent_snapshot {
            let op = if a.is_write { "W" } else { "R" };
            self.push_log(format!(
                "[MMIO] {op}{} 0x{:08x} = 0x{:08x} ({})",
                a.size,
                a.addr,
                a.value,
                describe_addr(a.addr)
            ));
        }

        Ok(())
    }

    pub fn clear_stall(&mut self) {
        self.stop_reason = None;
        self.loop_pc = None;
        self.hook_state.borrow_mut().pc_hits.clear();
    }

    pub fn set_mmio_override(&mut self, addr: u64, val: u64) {
        self.mmio.borrow_mut().overrides.insert(addr, val);
        // Clear any polling-loop halt so the user can resume execution with the new override
        self.clear_stall();
        self.push_log(format!(
            "[MMIO] Override set: 0x{addr:08x} -> 0x{val:08x} ({})",
            describe_addr(addr)
        ));
    }

    pub fn reset(&mut self) -> Result<()> {
        let ota = self.ota.clone();
        *self = Self::new(ota)?;
        Ok(())
    }

    pub fn regs(&self) -> [u32; 16] {
        let ids = [
            RegisterARM::R0,
            RegisterARM::R1,
            RegisterARM::R2,
            RegisterARM::R3,
            RegisterARM::R4,
            RegisterARM::R5,
            RegisterARM::R6,
            RegisterARM::R7,
            RegisterARM::R8,
            RegisterARM::R9,
            RegisterARM::R10,
            RegisterARM::R11,
            RegisterARM::R12,
            RegisterARM::SP,
            RegisterARM::LR,
            RegisterARM::PC,
        ];
        let mut out = [0u32; 16];
        for (i, id) in ids.iter().enumerate() {
            out[i] = self.uc.reg_read(*id).unwrap_or(0) as u32;
        }
        out
    }

    pub fn top_reads(&self, n: usize) -> Vec<(u64, usize)> {
        self.mmio.borrow().top_reads(n)
    }

    pub fn top_writes(&self, n: usize) -> Vec<(u64, usize)> {
        self.mmio.borrow().top_writes(n)
    }

    pub fn recent_mmio(&self, n: usize) -> Vec<MmioAccess> {
        self.mmio
            .borrow()
            .recent
            .iter()
            .rev()
            .take(n)
            .cloned()
            .rev()
            .collect()
    }

    pub fn overrides(&self) -> Vec<(u64, u64)> {
        let mut items: Vec<(u64, u64)> = self
            .mmio
            .borrow()
            .overrides
            .iter()
            .map(|(&k, &v)| (k, v))
            .collect();
        items.sort_by_key(|(k, _)| *k);
        items
    }

    pub fn total_mmio_ops(&self) -> usize {
        let mm = self.mmio.borrow();
        mm.read_counts.values().sum::<usize>() + mm.write_counts.values().sum::<usize>()
    }
}

fn execute_oneshot(
    mut uc: Unicorn<'static, ()>,
    mmio: Rc<RefCell<MmioState>>,
    start_pc: u64,
    end_pc: u64,
    hard_fault_pc: Option<u64>,
    max_steps: usize,
) -> Result<RunReport> {
    let hook_state = Rc::new(RefCell::new(HookState {
        burst_steps: 0,
        burst_limit: max_steps,
        hard_fault_pc,
        ..Default::default()
    }));
    attach_code_hook(&mut uc, Rc::clone(&hook_state), Rc::clone(&mmio))?;

    let emu_res = uc.emu_start(start_pc | 1, end_pc, 0, max_steps);
    let mut stop_reason = hook_state
        .borrow()
        .stop_reason
        .clone()
        .unwrap_or_else(|| {
            if hook_state.borrow().burst_steps >= max_steps {
                format!("reached max_steps ({max_steps})")
            } else {
                String::from("completed")
            }
        });
    if let Err(err) = emu_res {
        let cur_pc = uc.reg_read(RegisterARM::PC).unwrap_or(0);
        stop_reason = format!("unicorn error @ 0x{cur_pc:08x}: {err:?}");
    }

    let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
    let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
    let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
    let r3 = uc.reg_read(RegisterARM::R3).unwrap_or(0) as u32;
    let sp = uc.reg_read(RegisterARM::SP).unwrap_or(0) as u32;
    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;
    let pc = uc.reg_read(RegisterARM::PC).unwrap_or(0) as u32;

    let (steps, loop_pc, rom_calls) = {
        let mut hs = hook_state.borrow_mut();
        (hs.burst_steps, hs.loop_pc, std::mem::take(&mut hs.rom_calls))
    };
    let mut mm = mmio.borrow_mut();
    let auto_unblocks = std::mem::take(&mut mm.auto_events);
    Ok(RunReport {
        steps,
        stop_reason,
        r0,
        r1,
        r2,
        r3,
        sp,
        lr,
        pc,
        loop_pc,
        rom_calls,
        auto_unblocks,
        top_reads: mm.top_reads(10),
        top_writes: mm.top_writes(10),
        recent_mmio: mm.recent.iter().rev().take(8).cloned().rev().collect(),
    })
}

pub fn run_boot(ota: &OtaImage, max_steps: usize) -> Result<RunReport> {
    let (mut uc, mmio) = setup_unicorn(ota)?;
    uc.reg_write(RegisterARM::SP, ota.vectors.initial_sp as u64)
        .map_err(|e| anyhow!("reg_write SP failed: {e:?}"))?;
    uc.reg_write(RegisterARM::LR, 0xffff_ffff)
        .map_err(|e| anyhow!("reg_write LR failed: {e:?}"))?;

    let reset = ota.vectors.reset_handler as u64;
    let hf = (ota.vectors.hard_fault & !1) as u64;
    execute_oneshot(uc, mmio, reset, 0xffff_fffe, Some(hf), max_steps)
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
    execute_oneshot(uc, mmio, addr, RETURN_SENTINEL, Some(hf), max_steps)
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
    if !report.rom_calls.is_empty() {
        println!("  Mask ROM calls ({}):", report.rom_calls.len());
        for line in report.rom_calls.iter().take(16) {
            println!("    {line}");
        }
    }
    if !report.auto_unblocks.is_empty() {
        println!("  MMIO auto-unblocks ({}):", report.auto_unblocks.len());
        for line in report.auto_unblocks.iter().take(16) {
            println!("    {line}");
        }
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
