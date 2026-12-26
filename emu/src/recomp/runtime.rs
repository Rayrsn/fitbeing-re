//! Cached dynamic loader & Unicorn register bridge for pure-Rust AOT-lifted firmware modules.

#![allow(dead_code)]

use super::cpu::{CpuState, EXIT_UNLIFTED_PC};
use super::emit::{discover_cfg, emit_rust_module_with_hooks_and_entries};
use std::collections::BTreeSet;
use std::ffi::{c_char, c_void, CString};
use std::path::PathBuf;
use std::process::Command;
use unicorn_engine::{RegisterARM, Unicorn};

extern "C" {
    fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> i32;
}

const RTLD_NOW: i32 = 2;

const REGS: [RegisterARM; 15] = [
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
];

const S_REGS: [RegisterARM; 32] = [
    RegisterARM::S0, RegisterARM::S1, RegisterARM::S2, RegisterARM::S3,
    RegisterARM::S4, RegisterARM::S5, RegisterARM::S6, RegisterARM::S7,
    RegisterARM::S8, RegisterARM::S9, RegisterARM::S10, RegisterARM::S11,
    RegisterARM::S12, RegisterARM::S13, RegisterARM::S14, RegisterARM::S15,
    RegisterARM::S16, RegisterARM::S17, RegisterARM::S18, RegisterARM::S19,
    RegisterARM::S20, RegisterARM::S21, RegisterARM::S22, RegisterARM::S23,
    RegisterARM::S24, RegisterARM::S25, RegisterARM::S26, RegisterARM::S27,
    RegisterARM::S28, RegisterARM::S29, RegisterARM::S30, RegisterARM::S31,
];

pub struct AotEngine {
    handle: *mut c_void,
    run_fn: extern "C" fn(&mut CpuState) -> u32,
    pub lifted_insns: usize,
    pub lifted_funcs: usize,
}

// Safety: `handle` points to an immutable loaded `.so`; `run_fn` only mutates caller-supplied `CpuState`.
unsafe impl Send for AotEngine {}

impl AotEngine {
    /// Builds (or loads cached) pure-Rust AOT module spanning multiple code regions (e.g. Flash
    /// XIP + live SRAM `.ramfunc`).
    pub fn build_multi_cached(
        regions: &[(u32, u32, &[u8])],
        entry_pcs: &[u32],
        hook_pcs: &BTreeSet<u32>,
        return_sentinel: u32,
        cache_tag: &str,
        fixed_name: Option<&str>,
    ) -> Option<Self> {
        let (insns, funcs) = super::emit::discover_cfg_multi(regions, entry_pcs);
        if insns.is_empty() {
            return None;
        }
        let dir = PathBuf::from("/tmp/opencode");
        let _ = std::fs::create_dir_all(&dir);
        let (rs_path, so_path) = if let Some(name) = fixed_name {
            (dir.join(format!("{name}.rs")), dir.join(format!("{name}.so")))
        } else {
            let hash = crc32fast::hash(
                format!(
                    "{cache_tag}:{}:{}:{:x}:{}",
                    insns.len(),
                    hook_pcs.len(),
                    return_sentinel,
                    std::mem::size_of::<CpuState>(),
                )
                .as_bytes(),
            );
            (
                dir.join(format!("krono_aot_{cache_tag}_{hash:08x}.rs")),
                dir.join(format!("libkrono_aot_{cache_tag}_{hash:08x}.so")),
            )
        };
        if !so_path.exists() {
            let src = emit_rust_module_with_hooks_and_entries(&insns, hook_pcs, &funcs, return_sentinel);
            std::fs::write(&rs_path, &src).ok()?;
            eprintln!(
                "[AOT-BUILD] compiling {} funcs / {} insns / {} lines -> {}",
                funcs.len(),
                insns.len(),
                src.lines().count(),
                so_path.display()
            );
            let status = Command::new("rustc")
                .args([
                    "--edition=2021",
                    "--crate-type=cdylib",
                    "-C",
                    "opt-level=1",
                    "-C",
                    "codegen-units=16",
                    rs_path.to_str()?,
                    "-o",
                    so_path.to_str()?,
                ])
                .status()
                .ok()?;
            if !status.success() {
                return None;
            }
        }
        let mut engine = Self::load_so(&so_path)?;
        engine.lifted_insns = insns.len();
        engine.lifted_funcs = funcs.len();
        Some(engine)
    }

    /// Builds (or loads cached) pure-Rust AOT module for the given `entry_pcs` and `hook_pcs`.
    pub fn build_cached(
        xip: &[u8],
        flash_base: u32,
        text_end: u32,
        entry_pcs: &[u32],
        hook_pcs: &BTreeSet<u32>,
        return_sentinel: u32,
        cache_tag: &str,
    ) -> Option<Self> {
        let (insns, funcs) = discover_cfg(xip, flash_base, text_end, entry_pcs);
        if insns.is_empty() {
            return None;
        }
        let hash = crc32fast::hash(
            format!(
                "{cache_tag}:{}:{}:{}:{:x}:{}",
                xip.len(),
                insns.len(),
                hook_pcs.len(),
                return_sentinel,
                std::mem::size_of::<CpuState>(),
            )
            .as_bytes(),
        );
        let dir = PathBuf::from("/tmp/opencode");
        let _ = std::fs::create_dir_all(&dir);
        let rs_path = dir.join(format!("krono_aot_{cache_tag}_{hash:08x}.rs"));
        let so_path = dir.join(format!("libkrono_aot_{cache_tag}_{hash:08x}.so"));

        if !so_path.exists() {
            let src = emit_rust_module_with_hooks_and_entries(&insns, hook_pcs, &funcs, return_sentinel);
            std::fs::write(&rs_path, &src).ok()?;
            let status = Command::new("rustc")
                .args([
                    "--edition=2021",
                    "--crate-type=cdylib",
                    "-C",
                    "opt-level=1",
                    "-C",
                    "codegen-units=8",
                    rs_path.to_str()?,
                    "-o",
                    so_path.to_str()?,
                ])
                .status()
                .ok()?;
            if !status.success() {
                return None;
            }
        }

        let c_path = CString::new(so_path.to_str()?).ok()?;
        let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW) };
        if handle.is_null() {
            return None;
        }
        let abi_sym = unsafe { dlsym(handle, b"krono_recomp_abi_size\0".as_ptr() as *const c_char) };
        if abi_sym.is_null() {
            unsafe { dlclose(handle) };
            return None;
        }
        let abi_fn: extern "C" fn() -> usize = unsafe { std::mem::transmute(abi_sym) };
        if abi_fn() != std::mem::size_of::<CpuState>() {
            unsafe { dlclose(handle) };
            return None;
        }
        let sym = unsafe { dlsym(handle, b"krono_recomp_run\0".as_ptr() as *const c_char) };
        if sym.is_null() {
            unsafe { dlclose(handle) };
            return None;
        }
        let run_fn: extern "C" fn(&mut CpuState) -> u32 = unsafe { std::mem::transmute(sym) };
        Some(Self {
            handle,
            run_fn,
            lifted_insns: insns.len(),
            lifted_funcs: funcs.len(),
        })
    }

    pub fn load_so(so_path: &std::path::Path) -> Option<Self> {
        let c_path = CString::new(so_path.to_str()?).ok()?;
        let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_NOW) };
        if handle.is_null() {
            return None;
        }
        let abi_sym = unsafe { dlsym(handle, b"krono_recomp_abi_size\0".as_ptr() as *const c_char) };
        if abi_sym.is_null() {
            unsafe { dlclose(handle) };
            return None;
        }
        let abi_fn: extern "C" fn() -> usize = unsafe { std::mem::transmute(abi_sym) };
        if abi_fn() != std::mem::size_of::<CpuState>() {
            unsafe { dlclose(handle) };
            return None;
        }
        let sym = unsafe { dlsym(handle, b"krono_recomp_run\0".as_ptr() as *const c_char) };
        if sym.is_null() {
            unsafe { dlclose(handle) };
            return None;
        }
        let run_fn: extern "C" fn(&mut CpuState) -> u32 = unsafe { std::mem::transmute(sym) };
        Some(Self {
            handle,
            run_fn,
            lifted_insns: 0,
            lifted_funcs: 0,
        })
    }

    /// Syncs Unicorn architectural state into `cpu` once before a persistent native AOT loop.
    pub fn sync_from_uc(&self, uc: &Unicorn<()>, cpu: &mut CpuState, start_pc: u64) {
        for (i, &reg) in REGS.iter().enumerate() {
            cpu.r[i] = uc.reg_read(reg).unwrap_or(0) as u32;
        }
        for (i, &reg) in S_REGS.iter().enumerate() {
            cpu.s[i] = uc.reg_read(reg).unwrap_or(0) as u32;
        }
        cpu.r[15] = (start_pc as u32) & !1;
        let cpsr = uc.reg_read(RegisterARM::CPSR).unwrap_or(0) as u32;
        cpu.set_apsr(cpsr);
        cpu.primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0) as u32;
        cpu.basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0) as u32;
        cpu.control = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0) as u32;
        cpu.msp = uc.reg_read(RegisterARM::MSP).unwrap_or(0) as u32;
        cpu.psp = uc.reg_read(RegisterARM::PSP).unwrap_or(0) as u32;
        cpu.ipsr = uc.reg_read(RegisterARM::IPSR).unwrap_or(0) as u32;
    }

    /// Syncs `cpu` back to Unicorn once when leaving the persistent native AOT loop.
    pub fn sync_to_uc(&self, uc: &mut Unicorn<()>, cpu: &CpuState) {
        // Write CONTROL BEFORE MSP/PSP/SP so Unicorn selects the right banked stack pointer!
        let _ = uc.reg_write(RegisterARM::CONTROL, cpu.control as u64);
        let _ = uc.reg_write(RegisterARM::MSP, cpu.msp as u64);
        let _ = uc.reg_write(RegisterARM::PSP, cpu.psp as u64);
        for (i, &reg) in REGS.iter().enumerate() {
            let _ = uc.reg_write(reg, cpu.r[i] as u64);
        }
        for (i, &reg) in S_REGS.iter().enumerate() {
            let _ = uc.reg_write(reg, cpu.s[i] as u64);
        }
        let _ = uc.reg_write(RegisterARM::PC, (cpu.r[15] | 1) as u64);
        let cpsr = uc.reg_read(RegisterARM::CPSR).unwrap_or(0) as u32;
        let new_cpsr = (cpsr & 0x0fff_ffff) | cpu.apsr();
        let _ = uc.reg_write(RegisterARM::CPSR, new_cpsr as u64);
        let _ = uc.reg_write(RegisterARM::PRIMASK, cpu.primask as u64);
        let _ = uc.reg_write(RegisterARM::BASEPRI, cpu.basepri as u64);
        let _ = uc.reg_write(RegisterARM::IPSR, cpu.ipsr as u64);
    }

    /// Executes lifted Rust directly with zero Unicorn FFI overhead.
    #[inline]
    pub fn run_raw(&self, cpu: &mut CpuState, budget: u64) -> (u32, u64) {
        cpu.steps = 0;
        cpu.budget = budget;
        cpu.exit_reason = 0;
        cpu.fault_addr = 0;
        let rc = (self.run_fn)(cpu);
        (rc, cpu.steps)
    }

    /// Runs from current Unicorn architectural state (starting at `start_pc`) inside pure
    /// compiled Rust until exit. Returns `(exit_reason, steps_executed)`. If `EXIT_UNLIFTED_PC`
    /// occurred on entry with `steps == 0`, Unicorn state is untouched.
    pub fn run_from_uc(
        &self,
        uc: &mut Unicorn<()>,
        cpu: &mut CpuState,
        start_pc: u64,
        budget: u64,
    ) -> (u32, u64) {
        for (i, &reg) in REGS.iter().enumerate() {
            cpu.r[i] = uc.reg_read(reg).unwrap_or(0) as u32;
        }
        for (i, &reg) in S_REGS.iter().enumerate() {
            cpu.s[i] = uc.reg_read(reg).unwrap_or(0) as u32;
        }
        cpu.r[15] = (start_pc as u32) & !1;
        let cpsr = uc.reg_read(RegisterARM::CPSR).unwrap_or(0) as u32;
        cpu.set_apsr(cpsr);
        cpu.primask = uc.reg_read(RegisterARM::PRIMASK).unwrap_or(0) as u32;
        cpu.basepri = uc.reg_read(RegisterARM::BASEPRI).unwrap_or(0) as u32;
        cpu.control = uc.reg_read(RegisterARM::CONTROL).unwrap_or(0) as u32;
        cpu.msp = uc.reg_read(RegisterARM::MSP).unwrap_or(0) as u32;
        cpu.psp = uc.reg_read(RegisterARM::PSP).unwrap_or(0) as u32;
        cpu.ipsr = uc.reg_read(RegisterARM::IPSR).unwrap_or(0) as u32;
        cpu.steps = 0;
        cpu.budget = budget;
        cpu.exit_reason = 0;
        cpu.fault_addr = 0;

        let rc = (self.run_fn)(cpu);
        if rc == EXIT_UNLIFTED_PC && cpu.steps == 0 {
            return (rc, 0);
        }

        for (i, &reg) in REGS.iter().enumerate() {
            let _ = uc.reg_write(reg, cpu.r[i] as u64);
        }
        for (i, &reg) in S_REGS.iter().enumerate() {
            let _ = uc.reg_write(reg, cpu.s[i] as u64);
        }
        let _ = uc.reg_write(RegisterARM::PC, (cpu.r[15] | 1) as u64);
        let new_cpsr = (cpsr & 0x0fff_ffff) | cpu.apsr();
        let _ = uc.reg_write(RegisterARM::CPSR, new_cpsr as u64);
        let _ = uc.reg_write(RegisterARM::PRIMASK, cpu.primask as u64);
        let _ = uc.reg_write(RegisterARM::BASEPRI, cpu.basepri as u64);
        let _ = uc.reg_write(RegisterARM::IPSR, cpu.ipsr as u64);
        (rc, cpu.steps)
    }
}

impl Drop for AotEngine {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                dlclose(self.handle);
            }
        }
    }
}
