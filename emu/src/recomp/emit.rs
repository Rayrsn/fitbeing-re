//! Thumb-2 -> Pure-Rust AOT emitter.
//!
//! Takes a CFG (set of verified decoded `Insn`s indexed by PC) and generates a single
//! standalone Rust module compiling directly through LLVM `-O` against `CpuState` + `SharedBus`.
//! Every control-flow transfer preserves exact guest PC/LR/SP/NZCV semantics so any unlifted PC,
//! MMIO access, WFI, SVC, Mask ROM stub, or budget expiry cleanly exits to the host runtime.

#![allow(dead_code)]

use super::thumb::{decode, AluOp, Insn, InsnKind, MemSize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;

/// Multi-region CFG discovery (e.g., Flash XIP + live SRAM `.ramfunc`).
pub fn discover_cfg_multi(
    regions: &[(u32, u32, &[u8])],
    entry_pcs: &[u32],
) -> (BTreeMap<u32, Insn>, BTreeSet<u32>) {
    let mut insns: BTreeMap<u32, Insn> = BTreeMap::new();
    let mut funcs: BTreeSet<u32> = BTreeSet::new();
    let mut queue: VecDeque<u32> = VecDeque::new();
    let mut visited: BTreeSet<u32> = BTreeSet::new();
    let mut entry_cmp: BTreeMap<u32, (u8, u32)> = BTreeMap::new();

    let in_regions = |addr: u32| -> bool {
        regions.iter().any(|&(base, end, _)| addr >= base && addr < end)
    };
    let read_slice = |addr: u32| -> Option<&[u8]> {
        for &(base, end, data) in regions {
            if addr >= base && addr < end {
                let off = (addr - base) as usize;
                if off < data.len() {
                    return Some(&data[off..data.len().min(off + 4)]);
                }
            }
        }
        None
    };

    for &ep in entry_pcs {
        let addr = ep & !1;
        if in_regions(addr) {
            funcs.insert(addr);
            if visited.insert(addr) {
                queue.push_back(addr);
            }
        }
    }

    while let Some(pc) = queue.pop_front() {
        let mut cur = pc;
        let mut it_rem: u8 = 0;
        let mut prev_cmp_imm: Option<(u8, u32)> = entry_cmp.get(&pc).copied();
        for _ in 0..512 {
            if insns.contains_key(&cur) {
                break;
            }
            let Some(bytes) = read_slice(cur) else {
                break;
            };
            let Ok(insn) = decode(cur, bytes) else {
                break;
            };
            let next = cur.wrapping_add(insn.len as u32);
            insns.insert(cur, insn);

            let in_it = it_rem > 0;
            if let InsnKind::It { mask, .. } = insn.kind {
                it_rem = if (mask & 0x1) != 0 {
                    4
                } else if (mask & 0x2) != 0 {
                    3
                } else if (mask & 0x4) != 0 {
                    2
                } else {
                    1
                };
                cur = next;
                continue;
            }
            if in_it {
                it_rem -= 1;
            }

            let mut stop = false;
            match insn.kind {
                InsnKind::B { target } => {
                    if in_regions(target) && visited.insert(target) {
                        queue.push_back(target);
                    }
                    if !in_it {
                        stop = true;
                    }
                }
                InsnKind::BCond { target, .. } | InsnKind::Cbz { target, .. } => {
                    if let Some(cmp_b) = prev_cmp_imm {
                        entry_cmp.entry(target).or_insert(cmp_b);
                    }
                    if in_regions(target) && visited.insert(target) {
                        queue.push_back(target);
                    }
                }
                InsnKind::Bl { target } => {
                    if in_regions(target) {
                        funcs.insert(target);
                        if visited.insert(target) {
                            queue.push_back(target);
                        }
                    }
                }
                InsnKind::Bx { .. } => {
                    if !in_it {
                        stop = true;
                    }
                }
                InsnKind::Pop { regs } if (regs & (1 << 15)) != 0 => {
                    if !in_it {
                        stop = true;
                    }
                }
                InsnKind::Ldm { regs, .. } if (regs & (1 << 15)) != 0 => {
                    if !in_it {
                        stop = true;
                    }
                }
                InsnKind::LoadImm { rt: 15, .. }
                | InsnKind::LoadReg { rt: 15, .. }
                | InsnKind::LdrLit { rt: 15, .. } => {
                    if !in_it {
                        stop = true;
                    }
                }
                InsnKind::TableBranch { halfword, rn, rm } => {
                    if rn == 15 {
                        let base = next;
                        let max_cases = match prev_cmp_imm {
                            Some((cr, bound)) if cr == rm && bound < 64 => bound + 1,
                            _ => 0,
                        };
                        for idx in 0..max_cases {
                            let tbl_off = if halfword {
                                base.wrapping_add(idx * 2)
                            } else {
                                base.wrapping_add(idx)
                            };
                            let Some(ts) = read_slice(tbl_off) else {
                                break;
                            };
                            let entry = if halfword && ts.len() >= 2 {
                                u16::from_le_bytes([ts[0], ts[1]]) as u32
                            } else if !halfword && !ts.is_empty() {
                                ts[0] as u32
                            } else {
                                break;
                            };
                            let tgt = base.wrapping_add(entry * 2);
                            if tgt >= base && tgt < base.wrapping_add(0x400) && in_regions(tgt) {
                                if visited.insert(tgt) {
                                    queue.push_back(tgt);
                                }
                            } else {
                                break;
                            }
                        }
                    }
                    stop = true;
                }
                InsnKind::AluImm { op: AluOp::Cmp, rn, imm, .. } => {
                    prev_cmp_imm = Some((rn, imm));
                }
                InsnKind::Wfi | InsnKind::Svc { .. } => {
                    stop = true;
                }
                _ => {}
            }
            if stop {
                break;
            }
            cur = next;
        }
    }

    (insns, funcs)
}

/// Recursively decodes reachable instructions from `entry_pcs` within `[text_start, text_end)`.
/// Stops at terminators, indirect branches (unless `extra_targets` supplies them), and unknown
/// opcodes — never walks blindly into inline literal pools.
pub fn discover_cfg(
    flash: &[u8],
    flash_base: u32,
    text_end: u32,
    entry_pcs: &[u32],
) -> (BTreeMap<u32, Insn>, BTreeSet<u32>) {
    discover_cfg_multi(&[(flash_base, text_end, flash)], entry_pcs)
}

/// Emits a self-contained Rust source file with a `#[no_mangle] pub extern "C" fn krono_recomp_run(cpu: &mut CpuState) -> u32`.
///
/// Any PC in `hook_pcs` is forced out to `EXIT_UNLIFTED_PC` so Unicorn's exact-address hooks
/// (`sw_lz4`, `sw_memcpy`, `gui_thread_check`, `k_thread_priority_set`, etc.) fire identically.
pub fn emit_rust_module_with_hooks(
    insns: &BTreeMap<u32, Insn>,
    hook_pcs: &BTreeSet<u32>,
    return_sentinel: u32,
) -> String {
    let empty = BTreeSet::new();
    emit_rust_module_with_hooks_and_entries(insns, hook_pcs, &empty, return_sentinel)
}

pub fn emit_rust_module_with_hooks_and_entries(
    insns: &BTreeMap<u32, Insn>,
    hook_pcs: &BTreeSet<u32>,
    extra_leaders: &BTreeSet<u32>,
    return_sentinel: u32,
) -> String {
    let mut out = String::with_capacity(insns.len() * 140 + 4096);
    out.push_str(
r#"#![allow(unused_variables, unused_mut, unused_assignments, dead_code, non_snake_case, unreachable_code)]

const SRAM_BASE: u32 = 0x2ff0_0000;
const SRAM_SIZE: u32 = 2 * 1024 * 1024;
const PSRAM_BASE: u32 = 0x3800_0000;
const PSRAM_SIZE: u32 = 8 * 1024 * 1024;
const FLASH_BASE: u32 = 0x1000_0000;
const NOR_XIP_BASE: u32 = 0x1200_0000;

const EXIT_OK: u32 = 0;
const EXIT_UNLIFTED_PC: u32 = 1;
const EXIT_MMIO: u32 = 2;
const EXIT_BUDGET: u32 = 3;
const EXIT_WFI: u32 = 4;
const EXIT_RETURN: u32 = 5;
const EXIT_TRAP: u32 = 6;
const EXIT_SVC: u32 = 7;

#[repr(C)]
pub struct CpuState {
    pub r: [u32; 16],
    pub n: u32, pub z: u32, pub c: u32, pub v: u32,
    pub primask: u32, pub basepri: u32, pub control: u32,
    pub msp: u32, pub psp: u32,
    pub it_state: u32,
    pub steps: u64, pub budget: u64,
    pub exit_reason: u32, pub fault_addr: u32,
    pub sram: *mut u8, pub psram: *mut u8,
    pub flash: *const u8, pub flash_len: usize,
    pub nor: *const u8, pub nor_len: usize,
    pub host_ctx: *mut core::ffi::c_void,
    pub mmio_read: Option<extern "C" fn(*mut core::ffi::c_void, u32, u32, usize, *mut u32) -> u32>,
    pub mmio_write: Option<extern "C" fn(*mut core::ffi::c_void, u32, u32, usize, u32) -> u32>,
    pub s: [u32; 32],
    pub ipsr: u32,
}

#[inline(always)]
fn cond_pass(cpu: &CpuState, cond: u8) -> bool {
    match cond & 0xf {
        0x0 => cpu.z == 1,
        0x1 => cpu.z == 0,
        0x2 => cpu.c == 1,
        0x3 => cpu.c == 0,
        0x4 => cpu.n == 1,
        0x5 => cpu.n == 0,
        0x6 => cpu.v == 1,
        0x7 => cpu.v == 0,
        0x8 => cpu.c == 1 && cpu.z == 0,
        0x9 => cpu.c == 0 || cpu.z == 1,
        0xa => cpu.n == cpu.v,
        0xb => cpu.n != cpu.v,
        0xc => cpu.z == 0 && cpu.n == cpu.v,
        0xd => cpu.z == 1 || cpu.n != cpu.v,
        _ => true,
    }
}

#[inline(always)]
fn set_nz(cpu: &mut CpuState, res: u32) {
    cpu.n = res >> 31;
    cpu.z = (res == 0) as u32;
}

#[inline(always)]
fn set_nzc(cpu: &mut CpuState, res: u32, c: u32) {
    cpu.n = res >> 31;
    cpu.z = (res == 0) as u32;
    cpu.c = c & 1;
}

#[inline(always)]
fn add_c(cpu: &mut CpuState, a: u32, b: u32, cin: u32, s: bool) -> u32 {
    let su = (a as u64) + (b as u64) + ((cin & 1) as u64);
    let r = su as u32;
    if s {
        let ss = (a as i32 as i64) + (b as i32 as i64) + ((cin & 1) as i64);
        cpu.n = r >> 31;
        cpu.z = (r == 0) as u32;
        cpu.c = ((su >> 32) != 0) as u32;
        cpu.v = ((ss < i32::MIN as i64) || (ss > i32::MAX as i64)) as u32;
    }
    r
}

#[inline(always)]
fn shift_c(val: u32, ty: u8, n: u32, cin: u32) -> (u32, u32) {
    if n == 0 { return (val, cin & 1); }
    match ty & 3 {
        0 => if n < 32 { (val << n, (val >> (32 - n)) & 1) } else if n == 32 { (0, val & 1) } else { (0, 0) },
        1 => if n < 32 { (val >> n, (val >> (n - 1)) & 1) } else if n == 32 { (0, val >> 31) } else { (0, 0) },
        2 => if n < 32 { (((val as i32) >> n) as u32, (val >> (n - 1)) & 1) } else { let sg = val >> 31; (if sg != 0 { u32::MAX } else { 0 }, sg) },
        _ => { let k = n & 31; if k == 0 { (val, val >> 31) } else { let res = val.rotate_right(k); (res, res >> 31) } }
    }
}

#[cold]
#[inline(never)]
fn resolve_ro_slow(cpu: &CpuState, addr: u32, len: u32) -> Option<*const u8> {
    if addr >= FLASH_BASE && (addr.wrapping_sub(FLASH_BASE) as usize).checked_add(len as usize).is_some_and(|e| e <= cpu.flash_len) {
        return Some(unsafe { cpu.flash.add((addr - FLASH_BASE) as usize) });
    }
    if !cpu.nor.is_null() && addr >= NOR_XIP_BASE && (addr.wrapping_sub(NOR_XIP_BASE) as usize).checked_add(len as usize).is_some_and(|e| e <= cpu.nor_len) {
        return Some(unsafe { cpu.nor.add((addr - NOR_XIP_BASE) as usize) });
    }
    None
}

#[inline(always)]
fn resolve_ro(cpu: &CpuState, addr: u32, len: u32) -> Option<*const u8> {
    let ps = addr.wrapping_sub(PSRAM_BASE);
    if ps.saturating_add(len) <= PSRAM_SIZE {
        return Some(unsafe { cpu.psram.add(ps as usize) });
    }
    let sr = addr.wrapping_sub(SRAM_BASE);
    if sr.saturating_add(len) <= SRAM_SIZE {
        return Some(unsafe { cpu.sram.add(sr as usize) });
    }
    resolve_ro_slow(cpu, addr, len)
}

#[inline(always)]
fn resolve_rw(cpu: &CpuState, addr: u32, len: u32) -> Option<*mut u8> {
    let ps = addr.wrapping_sub(PSRAM_BASE);
    if ps.saturating_add(len) <= PSRAM_SIZE {
        return Some(unsafe { cpu.psram.add(ps as usize) });
    }
    let sr = addr.wrapping_sub(SRAM_BASE);
    if sr.saturating_add(len) <= SRAM_SIZE {
        return Some(unsafe { cpu.sram.add(sr as usize) });
    }
    None
}

#[cold]
#[inline(never)]
fn rd_slow(cpu: &mut CpuState, a: u32, len: usize) -> Option<u32> {
    if let Some(p) = resolve_ro_slow(cpu, a, len as u32) {
        return Some(match len {
            1 => unsafe { *p as u32 },
            2 => unsafe { (p as *const u16).read_unaligned().to_le() as u32 },
            _ => unsafe { (p as *const u32).read_unaligned().to_le() },
        });
    }
    if let Some(cb) = cpu.mmio_read {
        let mut out = 0u32;
        if cb(cpu.host_ctx, cpu.r[15], a, len, &mut out) != 0 {
            return Some(out);
        }
    }
    cpu.exit_reason = EXIT_MMIO;
    cpu.fault_addr = a;
    None
}

#[cold]
#[inline(never)]
fn wr_slow(cpu: &mut CpuState, a: u32, len: usize, v: u32) -> bool {
    if let Some(cb) = cpu.mmio_write {
        let rc = cb(cpu.host_ctx, cpu.r[15], a, len, v);
        if rc != 0 {
            if rc == 2 && cpu.primask == 0 && cpu.basepri == 0 {
                cpu.budget = cpu.steps;
            }
            return true;
        }
    }
    cpu.exit_reason = EXIT_MMIO;
    cpu.fault_addr = a;
    false
}

#[inline(always)] fn rd8(cpu: &mut CpuState, a: u32) -> Option<u32> { let ps = a.wrapping_sub(PSRAM_BASE); if ps < PSRAM_SIZE { return Some(unsafe { *cpu.psram.add(ps as usize) as u32 }); } let sr = a.wrapping_sub(SRAM_BASE); if sr < SRAM_SIZE { return Some(unsafe { *cpu.sram.add(sr as usize) as u32 }); } rd_slow(cpu, a, 1) }
#[inline(always)] fn rd16(cpu: &mut CpuState, a: u32) -> Option<u32> { let ps = a.wrapping_sub(PSRAM_BASE); if ps.saturating_add(2) <= PSRAM_SIZE { return Some(unsafe { (cpu.psram.add(ps as usize) as *const u16).read_unaligned().to_le() as u32 }); } let sr = a.wrapping_sub(SRAM_BASE); if sr.saturating_add(2) <= SRAM_SIZE { return Some(unsafe { (cpu.sram.add(sr as usize) as *const u16).read_unaligned().to_le() as u32 }); } rd_slow(cpu, a, 2) }
#[inline(always)] fn rd32(cpu: &mut CpuState, a: u32) -> Option<u32> { let ps = a.wrapping_sub(PSRAM_BASE); if ps.saturating_add(4) <= PSRAM_SIZE { return Some(unsafe { (cpu.psram.add(ps as usize) as *const u32).read_unaligned().to_le() }); } let sr = a.wrapping_sub(SRAM_BASE); if sr.saturating_add(4) <= SRAM_SIZE { return Some(unsafe { (cpu.sram.add(sr as usize) as *const u32).read_unaligned().to_le() }); } rd_slow(cpu, a, 4) }
#[inline(always)] fn wr8(cpu: &mut CpuState, a: u32, v: u32) -> bool { if let Some(p) = resolve_rw(cpu, a, 1) { unsafe { *p = v as u8; } true } else { wr_slow(cpu, a, 1, v) } }
#[inline(always)] fn wr16(cpu: &mut CpuState, a: u32, v: u32) -> bool { if let Some(p) = resolve_rw(cpu, a, 2) { unsafe { (p as *mut u16).write_unaligned((v as u16).to_le()); } true } else { wr_slow(cpu, a, 2, v) } }
#[inline(always)] fn wr32(cpu: &mut CpuState, a: u32, v: u32) -> bool { if let Some(p) = resolve_rw(cpu, a, 4) { unsafe { (p as *mut u32).write_unaligned(v.to_le()); } true } else { wr_slow(cpu, a, 4, v) } }

#[no_mangle]
pub extern "C" fn krono_recomp_abi_size() -> usize {
    core::mem::size_of::<CpuState>()
}

#[no_mangle]
pub extern "C" fn krono_recomp_run(cpu: &mut CpuState) -> u32 {
    let mut pc: u32 = cpu.r[15] & !1;
    let sentinel: u32 = "#);
    let _ = writeln!(out, "0x{return_sentinel:08x};");
    out.push_str(
r#"    loop {
        if (pc & !1) == (sentinel & !1) {
            cpu.r[15] = pc;
            cpu.exit_reason = EXIT_RETURN;
            return EXIT_RETURN;
        }
        if cpu.steps >= cpu.budget {
            cpu.r[15] = pc;
            cpu.exit_reason = EXIT_BUDGET;
            return EXIT_BUDGET;
        }
        match pc {
"#);

    // Build basic-block leaders: every instruction targeted by a branch, `bl`, `cbz`, `hook_pcs`,
    // or fallthrough after a branch/terminator, plus the lowest instruction in each contiguous run.
    let mut leaders: BTreeSet<u32> = BTreeSet::new();
    let mut prev_end: Option<u32> = None;
    let mut prev_term = true;
    let mut skip_it = 0u8;
    for (&addr, insn) in insns {
        if prev_end != Some(addr) {
            skip_it = 0;
        }
        if skip_it > 0 {
            skip_it -= 1;
        } else if prev_term
            || prev_end != Some(addr)
            || hook_pcs.contains(&addr)
            || extra_leaders.contains(&addr)
        {
            leaders.insert(addr);
        }
        if let InsnKind::It { mask, .. } = insn.kind {
            skip_it = if (mask & 1) != 0 { 4 } else if (mask & 2) != 0 { 3 } else if (mask & 4) != 0 { 2 } else { 1 };
        }
        let next = addr.wrapping_add(insn.len as u32);
        prev_end = Some(next);
        prev_term = matches!(
            insn.kind,
            InsnKind::B { .. }
                | InsnKind::BCond { .. }
                | InsnKind::Bl { .. }
                | InsnKind::Bx { .. }
                | InsnKind::Blx { .. }
                | InsnKind::Cbz { .. }
                | InsnKind::TableBranch { .. }
                | InsnKind::It { .. }
                | InsnKind::Wfi
                | InsnKind::Svc { .. }
                | InsnKind::Msr { .. }
                | InsnKind::Cps { .. }
                | InsnKind::LoadImm { rt: 15, .. }
                | InsnKind::LoadReg { rt: 15, .. }
                | InsnKind::LdrLit { rt: 15, .. }
        ) || matches!(insn.kind, InsnKind::Pop { regs } | InsnKind::Ldm { regs, .. } if (regs & (1 << 15)) != 0);
        match insn.kind {
            InsnKind::B { target }
            | InsnKind::BCond { target, .. }
            | InsnKind::Bl { target }
            | InsnKind::Cbz { target, .. } => {
                if insns.contains_key(&target) {
                    leaders.insert(target);
                }
            }
            _ => {}
        }
    }

    // Group basic-block leaders by 4 KiB page so LLVM optimizes each page independently
    // (compiles 10x-100x faster on thousands of functions while preserving intra-page direct jumps).
    let mut pages: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &bb_start in &leaders {
        pages.entry(bb_start >> 12).or_default().push(bb_start);
    }

    for &page in pages.keys() {
        let _ = writeln!(out, "            0x{page:05x}000..=0x{page:05x}fff => {{");
        let _ = writeln!(out, "                let rc = page_{page:05x}(cpu, &mut pc, sentinel);");
        out.push_str("                if rc != EXIT_OK { return rc; }\n");
        out.push_str("            }\n");
    }

    out.push_str(
r#"            _ => {
                cpu.r[15] = pc;
                cpu.exit_reason = EXIT_UNLIFTED_PC;
                return EXIT_UNLIFTED_PC;
            }
        }
    }
}
"#);

    for (&page, page_leaders) in &pages {
        let _ = writeln!(out, "fn page_{page:05x}(cpu: &mut CpuState, pc_out: &mut u32, sentinel: u32) -> u32 {{");
        out.push_str("    let mut pc = *pc_out;\n");
        out.push_str("    loop {\n");
        out.push_str("        if (pc & !1) == (sentinel & !1) { cpu.r[15] = pc; cpu.exit_reason = EXIT_RETURN; *pc_out = pc; return EXIT_RETURN; }\n");
        out.push_str("        if cpu.steps >= cpu.budget { cpu.r[15] = pc; cpu.exit_reason = EXIT_BUDGET; *pc_out = pc; return EXIT_BUDGET; }\n");
        let _ = writeln!(out, "        if (pc >> 12) != 0x{page:05x} {{ *pc_out = pc; return EXIT_OK; }}");
        let _ = writeln!(out, "        match pc {{");
        for &bb_start in page_leaders {
            if hook_pcs.contains(&bb_start) {
                continue;
            }
            let _ = writeln!(out, "            0x{bb_start:08x} => {{");
            let mut cur = bb_start;
            let mut bb_steps = 0u64;
            let mut it_queue: VecDeque<u8> = VecDeque::new();
            loop {
                let Some(insn) = insns.get(&cur) else {
                    let _ = writeln!(out, "                cpu.steps += {bb_steps}; pc = 0x{cur:08x};");
                    break;
                };
                let next = cur.wrapping_add(insn.len as u32);

                if let InsnKind::It { first_cond, mask } = insn.kind {
                    let count = if (mask & 1) != 0 { 4 } else if (mask & 2) != 0 { 3 } else if (mask & 4) != 0 { 2 } else { 1 };
                    let base_lsb = first_cond & 1;
                    it_queue.clear();
                    it_queue.push_back(first_cond);
                    for k in 0..(count - 1) {
                        let bit = (mask >> (3 - k)) & 1;
                        let c = (first_cond & 0xe) | if bit == base_lsb { base_lsb } else { base_lsb ^ 1 };
                        it_queue.push_back(c);
                    }
                    bb_steps += 1;
                    cur = next;
                    continue;
                }

                let cond_opt = it_queue.pop_front();
                let in_it = cond_opt.is_some();
                if let Some(cond) = cond_opt {
                    let _ = writeln!(out, "                if cond_pass(cpu, {cond}) {{");
                }
                emit_insn(&mut out, insn, next, bb_steps + 1, in_it);
                bb_steps += 1;
                if cond_opt.is_some() {
                    out.push_str("                }\n");
                }

                let is_term = matches!(
                    insn.kind,
                    InsnKind::B { .. }
                        | InsnKind::BCond { .. }
                        | InsnKind::Bl { .. }
                        | InsnKind::Bx { .. }
                        | InsnKind::Blx { .. }
                        | InsnKind::Cbz { .. }
                        | InsnKind::TableBranch { .. }
                        | InsnKind::Wfi
                        | InsnKind::Svc { .. }
                        | InsnKind::Msr { .. }
                        | InsnKind::Cps { .. }
                        | InsnKind::LoadImm { rt: 15, .. }
                        | InsnKind::LoadReg { rt: 15, .. }
                        | InsnKind::LdrLit { rt: 15, .. }
                ) || matches!(insn.kind, InsnKind::Pop { regs } | InsnKind::Ldm { regs, .. } if (regs & (1 << 15)) != 0);

                if !it_queue.is_empty() {
                    cur = next;
                    continue;
                }
                if is_term {
                    if in_it
                        || matches!(
                            insn.kind,
                            InsnKind::BCond { .. }
                                | InsnKind::Cbz { .. }
                                | InsnKind::Msr { .. }
                                | InsnKind::Cps { .. }
                        )
                    {
                        let _ = writeln!(out, "                cpu.steps += {bb_steps}; pc = 0x{next:08x};");
                    }
                    break;
                }
                if leaders.contains(&next) {
                    let _ = writeln!(out, "                cpu.steps += {bb_steps}; pc = 0x{next:08x};");
                    break;
                }
                cur = next;
            }
            out.push_str("            }\n");
        }
        out.push_str(
r#"            _ => {
                cpu.r[15] = pc;
                cpu.exit_reason = EXIT_UNLIFTED_PC;
                *pc_out = pc;
                return EXIT_UNLIFTED_PC;
            }
        }
    }
}
"#);
    }
    out
}

pub fn emit_rust_module(
    insns: &BTreeMap<u32, Insn>,
    return_sentinel: u32,
) -> String {
    emit_rust_module_with_hooks(insns, &BTreeSet::new(), return_sentinel)
}

fn emit_insn(out: &mut String, insn: &Insn, next: u32, steps_so_far: u64, in_it: bool) {
    let pc = insn.pc;
    let pfx = if in_it { "                    " } else { "                " };
    let bail = format!("{{ cpu.steps += {steps_so_far}; cpu.r[15] = 0x{pc:08x}; return cpu.exit_reason; }}");
    let ret_pc = |expr: &str| {
        format!("{pfx}cpu.steps += {steps_so_far}; pc = ({expr}) & !1; continue;\n")
    };
    let read_reg = |r: u8| -> String {
        if r == 15 { format!("0x{:08x}u32", (pc + 4) & !3) } else { format!("cpu.r[{r}]") }
    };

    match insn.kind {
        InsnKind::Nop | InsnKind::Barrier | InsnKind::It { .. } => {}
        InsnKind::Wfi => {
            let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{next:08x}; cpu.exit_reason = EXIT_WFI; return EXIT_WFI;");
        }
        InsnKind::Svc { imm } => {
            let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{next:08x}; cpu.fault_addr = {imm}; cpu.exit_reason = EXIT_SVC; return EXIT_SVC;");
        }
        InsnKind::Movw { rd, imm } => {
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = 0x{imm:04x};");
        }
        InsnKind::Movt { rd, imm } => {
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = (cpu.r[{rd}] & 0x0000_ffff) | (0x{imm:04x} << 16);");
        }
        InsnKind::Adr { rd, target } => {
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = 0x{target:08x};");
        }
        InsnKind::AluImm { op, s, rd, rn, imm, carry } => {
            let a = read_reg(rn);
            // ARMv7-M: 16-bit ALU ops inside an IT block do NOT update flags; 32-bit `S` ops DO!
            let s_eff = (s && (!in_it || insn.len == 4)) || matches!(op, AluOp::Cmp | AluOp::Cmn | AluOp::Tst | AluOp::Teq);
            match op {
                AluOp::Mov => {
                    let _ = writeln!(out, "{pfx}let _v = 0x{imm:08x}u32; cpu.r[{rd}] = _v;");
                    if s_eff {
                        if let Some(c) = carry {
                            let _ = writeln!(out, "{pfx}set_nzc(cpu, _v, {c});");
                        } else {
                            let _ = writeln!(out, "{pfx}set_nz(cpu, _v);");
                        }
                    }
                }
                AluOp::Mvn => {
                    let _ = writeln!(out, "{pfx}let _v = !0x{imm:08x}u32; cpu.r[{rd}] = _v;");
                    if s_eff {
                        if let Some(c) = carry {
                            let _ = writeln!(out, "{pfx}set_nzc(cpu, _v, {c});");
                        } else {
                            let _ = writeln!(out, "{pfx}set_nz(cpu, _v);");
                        }
                    }
                }
                AluOp::Add => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, 0x{imm:08x}u32, 0, {s_eff});"); }
                AluOp::Sub => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, !0x{imm:08x}u32, 1, {s_eff});"); }
                AluOp::Rsb => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, 0x{imm:08x}u32, !{a}, 1, {s_eff});"); }
                AluOp::Adc => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, 0x{imm:08x}u32, cpu.c, {s_eff});"); }
                AluOp::Sbc => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, !0x{imm:08x}u32, cpu.c, {s_eff});"); }
                AluOp::Cmp => { let _ = writeln!(out, "{pfx}let _ = add_c(cpu, {a}, !0x{imm:08x}u32, 1, true);"); }
                AluOp::Cmn => { let _ = writeln!(out, "{pfx}let _ = add_c(cpu, {a}, 0x{imm:08x}u32, 0, true);"); }
                AluOp::And | AluOp::Orr | AluOp::Orn | AluOp::Eor | AluOp::Bic | AluOp::Tst | AluOp::Teq => {
                    let expr = match op {
                        AluOp::And | AluOp::Tst => format!("{a} & 0x{imm:08x}u32"),
                        AluOp::Orr => format!("{a} | 0x{imm:08x}u32"),
                        AluOp::Orn => format!("{a} | !0x{imm:08x}u32"),
                        AluOp::Eor | AluOp::Teq => format!("{a} ^ 0x{imm:08x}u32"),
                        _ => format!("{a} & !0x{imm:08x}u32"),
                    };
                    let _ = writeln!(out, "{pfx}let _v = {expr};");
                    if !matches!(op, AluOp::Tst | AluOp::Teq) {
                        let _ = writeln!(out, "{pfx}cpu.r[{rd}] = _v;");
                    }
                    if s_eff {
                        if let Some(c) = carry {
                            let _ = writeln!(out, "{pfx}set_nzc(cpu, _v, {c});");
                        } else {
                            let _ = writeln!(out, "{pfx}set_nz(cpu, _v);");
                        }
                    }
                }
            }
        }
        InsnKind::AluReg { op, s, rd, rn, rm, shift, shift_n } => {
            let a = read_reg(rn);
            let b = read_reg(rm);
            let ty = shift as u8;
            let s_eff = (s && (!in_it || insn.len == 4)) || matches!(op, AluOp::Cmp | AluOp::Cmn | AluOp::Tst | AluOp::Teq);
            if shift_n == 0 {
                let _ = writeln!(out, "{pfx}let (_b, _sc) = ({b}, cpu.c);");
            } else {
                let _ = writeln!(out, "{pfx}let (_b, _sc) = shift_c({b}, {ty}, {shift_n}, cpu.c);");
            }
            match op {
                AluOp::Mov => {
                    let _ = writeln!(out, "{pfx}cpu.r[{rd}] = _b;");
                    if s_eff { let _ = writeln!(out, "{pfx}set_nzc(cpu, _b, _sc);"); }
                }
                AluOp::Mvn => {
                    let _ = writeln!(out, "{pfx}let _v = !_b; cpu.r[{rd}] = _v;");
                    if s_eff { let _ = writeln!(out, "{pfx}set_nzc(cpu, _v, _sc);"); }
                }
                AluOp::Add => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, _b, 0, {s_eff});"); }
                AluOp::Sub => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, !_b, 1, {s_eff});"); }
                AluOp::Rsb => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, _b, !{a}, 1, {s_eff});"); }
                AluOp::Adc => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, _b, cpu.c, {s_eff});"); }
                AluOp::Sbc => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = add_c(cpu, {a}, !_b, cpu.c, {s_eff});"); }
                AluOp::Cmp => { let _ = writeln!(out, "{pfx}let _ = add_c(cpu, {a}, !_b, 1, true);"); }
                AluOp::Cmn => { let _ = writeln!(out, "{pfx}let _ = add_c(cpu, {a}, _b, 0, true);"); }
                AluOp::And | AluOp::Orr | AluOp::Orn | AluOp::Eor | AluOp::Bic | AluOp::Tst | AluOp::Teq => {
                    let expr = match op {
                        AluOp::And | AluOp::Tst => format!("{a} & _b"),
                        AluOp::Orr => format!("{a} | _b"),
                        AluOp::Orn => format!("{a} | !_b"),
                        AluOp::Eor | AluOp::Teq => format!("{a} ^ _b"),
                        _ => format!("{a} & !_b"),
                    };
                    let _ = writeln!(out, "{pfx}let _v = {expr};");
                    if !matches!(op, AluOp::Tst | AluOp::Teq) {
                        let _ = writeln!(out, "{pfx}cpu.r[{rd}] = _v;");
                    }
                    if s_eff { let _ = writeln!(out, "{pfx}set_nzc(cpu, _v, _sc);"); }
                }
            }
        }
        InsnKind::ShiftReg { shift, s, rd, rn, rm } => {
            let ty = shift as u8;
            let _ = writeln!(out, "{pfx}let (_v, _sc) = shift_c(cpu.r[{rn}], {ty}, cpu.r[{rm}] & 0xff, cpu.c); cpu.r[{rd}] = _v;");
            if s && (!in_it || insn.len == 4) {
                let _ = writeln!(out, "{pfx}set_nzc(cpu, _v, _sc);");
            }
        }
        InsnKind::LoadImm { size, rt, rn, imm, index, wback } => {
            let base = read_reg(rn);
            let _ = writeln!(out, "{pfx}let _off = ({base}).wrapping_add({imm}i32 as u32);");
            let addr_expr = if index { "_off" } else { &base };
            emit_load(out, pfx, size, rt, addr_expr, &bail);
            if wback && rt != rn {
                let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _off;");
            }
            if rt == 15 {
                out.push_str(&ret_pc("cpu.r[15]"));
            }
        }
        InsnKind::StoreImm { size, rt, rn, imm, index, wback } => {
            let base = read_reg(rn);
            let _ = writeln!(out, "{pfx}let _off = ({base}).wrapping_add({imm}i32 as u32);");
            let addr_expr = if index { "_off" } else { &base };
            emit_store(out, pfx, size, rt, addr_expr, &bail);
            if wback {
                let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _off;");
            }
        }
        InsnKind::LoadReg { size, rt, rn, rm, shift } => {
            let _ = writeln!(out, "{pfx}let _a = cpu.r[{rn}].wrapping_add(cpu.r[{rm}] << {shift});");
            emit_load(out, pfx, size, rt, "_a", &bail);
            if rt == 15 {
                out.push_str(&ret_pc("cpu.r[15]"));
            }
        }
        InsnKind::StoreReg { size, rt, rn, rm, shift } => {
            let _ = writeln!(out, "{pfx}let _a = cpu.r[{rn}].wrapping_add(cpu.r[{rm}] << {shift});");
            emit_store(out, pfx, size, rt, "_a", &bail);
        }
        InsnKind::LdrLit { rt, target, size } => {
            emit_load(out, pfx, size, rt, &format!("0x{target:08x}u32"), &bail);
            if rt == 15 {
                out.push_str(&ret_pc("cpu.r[15]"));
            }
        }
        InsnKind::Ldrd { rt, rt2, rn, imm, index, wback } => {
            let base = read_reg(rn);
            let _ = writeln!(out, "{pfx}let _off = ({base}).wrapping_add({imm}i32 as u32);");
            let addr_expr = if index { "_off" } else { &base };
            let _ = writeln!(out, "{pfx}let _ea = {addr_expr};");
            let _ = writeln!(out, "{pfx}let Some(_v0) = rd32(cpu, _ea) else {bail};");
            let _ = writeln!(out, "{pfx}let Some(_v1) = rd32(cpu, _ea.wrapping_add(4)) else {bail};");
            let _ = writeln!(out, "{pfx}cpu.r[{rt}] = _v0; cpu.r[{rt2}] = _v1;");
            if wback {
                let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _off;");
            }
        }
        InsnKind::Strd { rt, rt2, rn, imm, index, wback } => {
            let base = read_reg(rn);
            let _ = writeln!(out, "{pfx}let _off = ({base}).wrapping_add({imm}i32 as u32);");
            let addr_expr = if index { "_off" } else { &base };
            let _ = writeln!(out, "{pfx}let _ea = {addr_expr};");
            let _ = writeln!(out, "{pfx}if !wr32(cpu, _ea, cpu.r[{rt}]) {bail}");
            let _ = writeln!(out, "{pfx}if !wr32(cpu, _ea.wrapping_add(4), cpu.r[{rt2}]) {bail}");
            if wback {
                let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _off;");
            }
        }
        InsnKind::Push { regs } => {
            let cnt = regs.count_ones() * 4;
            let _ = writeln!(out, "{pfx}let mut _sp = cpu.r[13].wrapping_sub({cnt}); let _base = _sp;");
            for r in 0..16 {
                if (regs & (1 << r)) != 0 {
                    let _ = writeln!(out, "{pfx}if !wr32(cpu, _sp, cpu.r[{r}]) {bail} _sp = _sp.wrapping_add(4);");
                }
            }
            let _ = writeln!(out, "{pfx}cpu.r[13] = _base;");
        }
        InsnKind::Pop { regs } => {
            let _ = writeln!(out, "{pfx}let mut _sp = cpu.r[13];");
            for r in 0..15 {
                if (regs & (1 << r)) != 0 {
                    let _ = writeln!(out, "{pfx}let Some(_v) = rd32(cpu, _sp) else {bail}; cpu.r[{r}] = _v; _sp = _sp.wrapping_add(4);");
                }
            }
            if (regs & (1 << 15)) != 0 {
                let _ = writeln!(out, "{pfx}let Some(_np) = rd32(cpu, _sp) else {bail}; _sp = _sp.wrapping_add(4); cpu.r[13] = _sp;");
                out.push_str(&ret_pc("_np"));
            } else {
                let _ = writeln!(out, "{pfx}cpu.r[13] = _sp;");
            }
        }
        InsnKind::Ldm { rn, regs, wback, inc } => {
            let cnt = regs.count_ones() * 4;
            if inc {
                let _ = writeln!(out, "{pfx}let mut _a = cpu.r[{rn}]; let _end = _a.wrapping_add({cnt});");
            } else {
                let _ = writeln!(out, "{pfx}let _end = cpu.r[{rn}].wrapping_sub({cnt}); let mut _a = _end;");
            }
            for r in 0..15 {
                if (regs & (1 << r)) != 0 {
                    let _ = writeln!(out, "{pfx}let Some(_v) = rd32(cpu, _a) else {bail}; cpu.r[{r}] = _v; _a = _a.wrapping_add(4);");
                }
            }
            if (regs & (1 << 15)) != 0 {
                let _ = writeln!(out, "{pfx}let Some(_np) = rd32(cpu, _a) else {bail};");
                if wback && (regs & (1 << rn)) == 0 {
                    let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _end;");
                }
                out.push_str(&ret_pc("_np"));
            } else if wback && (regs & (1 << rn)) == 0 {
                let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _end;");
            }
        }
        InsnKind::Stm { rn, regs, wback, inc } => {
            let cnt = regs.count_ones() * 4;
            if inc {
                let _ = writeln!(out, "{pfx}let mut _a = cpu.r[{rn}]; let _end = _a.wrapping_add({cnt});");
            } else {
                let _ = writeln!(out, "{pfx}let _end = cpu.r[{rn}].wrapping_sub({cnt}); let mut _a = _end;");
            }
            for r in 0..16 {
                if (regs & (1 << r)) != 0 {
                    let _ = writeln!(out, "{pfx}if !wr32(cpu, _a, cpu.r[{r}]) {bail} _a = _a.wrapping_add(4);");
                }
            }
            if wback {
                let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _end;");
            }
        }
        InsnKind::Extend { signed, half, rd, rm, rot } => {
            let src = if rot == 0 { format!("cpu.r[{rm}]") } else { format!("cpu.r[{rm}].rotate_right({rot})") };
            let expr = match (signed, half) {
                (false, false) => format!("({src}) & 0xff"),
                (false, true) => format!("({src}) & 0xffff"),
                (true, false) => format!("(({src}) as i8) as i32 as u32"),
                (true, true) => format!("(({src}) as i16) as i32 as u32"),
            };
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = {expr};");
        }
        InsnKind::BitExtract { signed, rd, rn, lsb, width } => {
            if signed {
                let sh = 32u8.saturating_sub(width);
                let _ = writeln!(out, "{pfx}cpu.r[{rd}] = (((cpu.r[{rn}] >> {lsb}) << {sh}) as i32 >> {sh}) as u32;");
            } else {
                let mask = if width >= 32 { u32::MAX } else { (1u32 << width) - 1 };
                let _ = writeln!(out, "{pfx}cpu.r[{rd}] = (cpu.r[{rn}] >> {lsb}) & 0x{mask:08x}u32;");
            }
        }
        InsnKind::BitInsert { rd, rn, lsb, width } => {
            let mask = if width >= 32 { u32::MAX } else { ((1u32 << width) - 1) << lsb };
            if rn == 15 {
                let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.r[{rd}] & !0x{mask:08x}u32;");
            } else {
                let wmask = if width >= 32 { u32::MAX } else { (1u32 << width) - 1 };
                let _ = writeln!(out, "{pfx}cpu.r[{rd}] = (cpu.r[{rd}] & !0x{mask:08x}u32) | ((cpu.r[{rn}] & 0x{wmask:08x}u32) << {lsb});");
            }
        }
        InsnKind::Mul { rd, rn, rm } => {
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.r[{rn}].wrapping_mul(cpu.r[{rm}]);");
        }
        InsnKind::Mla { rd, rn, rm, ra } => {
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.r[{ra}].wrapping_add(cpu.r[{rn}].wrapping_mul(cpu.r[{rm}]));");
        }
        InsnKind::Mls { rd, rn, rm, ra } => {
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.r[{ra}].wrapping_sub(cpu.r[{rn}].wrapping_mul(cpu.r[{rm}]));");
        }
        InsnKind::MulLong { signed, rdlo, rdhi, rn, rm } => {
            if signed {
                let _ = writeln!(out, "{pfx}let _p = (cpu.r[{rn}] as i32 as i64).wrapping_mul(cpu.r[{rm}] as i32 as i64) as u64; cpu.r[{rdlo}] = _p as u32; cpu.r[{rdhi}] = (_p >> 32) as u32;");
            } else {
                let _ = writeln!(out, "{pfx}let _p = (cpu.r[{rn}] as u64).wrapping_mul(cpu.r[{rm}] as u64); cpu.r[{rdlo}] = _p as u32; cpu.r[{rdhi}] = (_p >> 32) as u32;");
            }
        }
        InsnKind::Div { signed, rd, rn, rm } => {
            if signed {
                let _ = writeln!(out, "{pfx}cpu.r[{rd}] = if cpu.r[{rm}] == 0 {{ 0 }} else {{ (cpu.r[{rn}] as i32).wrapping_div(cpu.r[{rm}] as i32) as u32 }};");
            } else {
                let _ = writeln!(out, "{pfx}cpu.r[{rd}] = if cpu.r[{rm}] == 0 {{ 0 }} else {{ cpu.r[{rn}] / cpu.r[{rm}] }};");
            }
        }
        InsnKind::Clz { rd, rm } => {
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.r[{rm}].leading_zeros();");
        }
        InsnKind::Rev { mode, rd, rm } => {
            match mode {
                0 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.r[{rm}].swap_bytes();"); }
                1 => { let _ = writeln!(out, "{pfx}let _x = cpu.r[{rm}]; cpu.r[{rd}] = ((_x & 0x00ff_00ff) << 8) | ((_x >> 8) & 0x00ff_00ff);"); }
                2 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.r[{rm}].reverse_bits();"); }
                _ => { let _ = writeln!(out, "{pfx}let _x = cpu.r[{rm}]; let _h = (((_x & 0xff) << 8) | ((_x >> 8) & 0xff)) as u16; cpu.r[{rd}] = (_h as i16) as i32 as u32;"); }
            }
        }
        InsnKind::B { target } => {
            out.push_str(&ret_pc(&format!("0x{target:08x}u32")));
        }
        InsnKind::BCond { cond, target } => {
            let _ = writeln!(out, "{pfx}if cond_pass(cpu, {cond}) {{ cpu.steps += {steps_so_far}; pc = 0x{target:08x}u32; continue; }}");
        }
        InsnKind::Bl { target } => {
            let _ = writeln!(out, "{pfx}cpu.r[14] = 0x{:08x}u32;", next | 1);
            out.push_str(&ret_pc(&format!("0x{target:08x}u32")));
        }
        InsnKind::Bx { rm } => {
            out.push_str(&ret_pc(&format!("cpu.r[{rm}]")));
        }
        InsnKind::Blx { rm } => {
            let _ = writeln!(out, "{pfx}let _t = cpu.r[{rm}]; cpu.r[14] = 0x{:08x}u32;", next | 1);
            out.push_str(&ret_pc("_t"));
        }
        InsnKind::Cbz { nonzero, rn, target } => {
            let cmp = if nonzero { "!=" } else { "==" };
            let _ = writeln!(out, "{pfx}if cpu.r[{rn}] {cmp} 0 {{ cpu.steps += {steps_so_far}; pc = 0x{target:08x}u32; continue; }}");
        }
        InsnKind::TableBranch { halfword, rn, rm } => {
            let base = if rn == 15 { format!("0x{next:08x}u32") } else { format!("cpu.r[{rn}]") };
            if halfword {
                let _ = writeln!(out, "{pfx}let Some(_h) = rd16(cpu, ({base}).wrapping_add(cpu.r[{rm}] << 1)) else {bail};");
                out.push_str(&ret_pc(&format!("0x{next:08x}u32.wrapping_add(_h << 1)")));
            } else {
                let _ = writeln!(out, "{pfx}let Some(_b) = rd8(cpu, ({base}).wrapping_add(cpu.r[{rm}])) else {bail};");
                out.push_str(&ret_pc(&format!("0x{next:08x}u32.wrapping_add(_b << 1)")));
            }
        }
        InsnKind::Ldrex { size, rt, rn, imm } => {
            let addr_expr = if imm == 0 { format!("cpu.r[{rn}]") } else { format!("cpu.r[{rn}].wrapping_add({imm})") };
            emit_load(out, pfx, size, rt, &addr_expr, &bail);
        }
        InsnKind::Strex { size, rd, rt, rn, imm } => {
            let addr_expr = if imm == 0 { format!("cpu.r[{rn}]") } else { format!("cpu.r[{rn}].wrapping_add({imm})") };
            emit_store(out, pfx, size, rt, &addr_expr, &bail);
            let _ = writeln!(out, "{pfx}cpu.r[{rd}] = 0;");
        }
        InsnKind::Mrs { rd, spec } => {
            match spec {
                0x00 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = (cpu.n << 31) | (cpu.z << 30) | (cpu.c << 29) | (cpu.v << 28);"); }
                0x01 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = (cpu.n << 31) | (cpu.z << 30) | (cpu.c << 29) | (cpu.v << 28) | (cpu.ipsr & 0x1ff);"); }
                0x03 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = (cpu.n << 31) | (cpu.z << 30) | (cpu.c << 29) | (cpu.v << 28) | (1 << 24) | (cpu.ipsr & 0x1ff);"); }
                0x05 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.ipsr & 0x1ff;"); }
                0x08 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.msp;"); }
                0x09 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.psp;"); }
                0x10 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.primask;"); }
                0x11 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.basepri;"); }
                0x13 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = 0;"); } // FAULTMASK
                0x14 => { let _ = writeln!(out, "{pfx}cpu.r[{rd}] = cpu.control;"); }
                _ => { let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{pc:08x}; cpu.exit_reason = EXIT_UNLIFTED_PC; return EXIT_UNLIFTED_PC;"); }
            }
        }
        InsnKind::Msr { rn, spec } => {
            match spec {
                0x08 => { let _ = writeln!(out, "{pfx}cpu.msp = cpu.r[{rn}]; if (cpu.control & 2) == 0 {{ cpu.r[13] = cpu.msp; }}"); }
                0x09 => { let _ = writeln!(out, "{pfx}cpu.psp = cpu.r[{rn}]; if (cpu.control & 2) != 0 {{ cpu.r[13] = cpu.psp; }}"); }
                0x10 => { let _ = writeln!(out, "{pfx}cpu.primask = cpu.r[{rn}] & 1;"); }
                0x11 => { let _ = writeln!(out, "{pfx}cpu.basepri = cpu.r[{rn}] & 0xff;"); }
                0x12 => { let _ = writeln!(out, "{pfx}let _bv = cpu.r[{rn}] & 0xff; if _bv != 0 && (cpu.basepri == 0 || _bv < cpu.basepri) {{ cpu.basepri = _bv; }}"); } // BASEPRI_MAX
                0x14 => { let _ = writeln!(out, "{pfx}cpu.control = cpu.r[{rn}] & 7;"); }
                _ => { let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{pc:08x}; cpu.exit_reason = EXIT_UNLIFTED_PC; return EXIT_UNLIFTED_PC;"); }
            }
        }
        InsnKind::Cps { disable, primask, .. } => {
            if primask {
                let v = if disable { 1 } else { 0 };
                let _ = writeln!(out, "{pfx}cpu.primask = {v};");
            }
        }
        InsnKind::Vpush { first_reg, words, double } => {
            let s_base = if double { (first_reg as usize) * 2 } else { first_reg as usize };
            let n = words as usize;
            if n == 0 || s_base + n > 32 {
                let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{pc:08x}; cpu.exit_reason = EXIT_UNLIFTED_PC; return EXIT_UNLIFTED_PC;");
            } else {
                let bytes = (n * 4) as u32;
                let _ = writeln!(out, "{pfx}let _vsp = cpu.r[13].wrapping_sub({bytes});");
                for i in 0..n {
                    let sr = s_base + i;
                    let off = (i * 4) as u32;
                    let _ = writeln!(out, "{pfx}if !wr32(cpu, _vsp.wrapping_add({off}), cpu.s[{sr}]) {bail};");
                }
                let _ = writeln!(out, "{pfx}cpu.r[13] = _vsp;");
            }
        }
        InsnKind::Vpop { first_reg, words, double } => {
            let s_base = if double { (first_reg as usize) * 2 } else { first_reg as usize };
            let n = words as usize;
            if n == 0 || s_base + n > 32 {
                let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{pc:08x}; cpu.exit_reason = EXIT_UNLIFTED_PC; return EXIT_UNLIFTED_PC;");
            } else {
                let bytes = (n * 4) as u32;
                let _ = writeln!(out, "{pfx}let _vsp = cpu.r[13];");
                for i in 0..n {
                    let sr = s_base + i;
                    let off = (i * 4) as u32;
                    let _ = writeln!(out, "{pfx}let Some(_vv) = rd32(cpu, _vsp.wrapping_add({off})) else {bail}; cpu.s[{sr}] = _vv;");
                }
                let _ = writeln!(out, "{pfx}cpu.r[13] = _vsp.wrapping_add({bytes});");
            }
        }
        InsnKind::Vldmia { rn, first_reg, words, double, wback } => {
            let s_base = if double { (first_reg as usize) * 2 } else { first_reg as usize };
            let n = words as usize;
            if n == 0 || s_base + n > 32 {
                let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{pc:08x}; cpu.exit_reason = EXIT_UNLIFTED_PC; return EXIT_UNLIFTED_PC;");
            } else {
                let bytes = (n * 4) as u32;
                let _ = writeln!(out, "{pfx}let _vbase = cpu.r[{rn}];");
                for i in 0..n {
                    let sr = s_base + i;
                    let off = (i * 4) as u32;
                    let _ = writeln!(out, "{pfx}let Some(_vv) = rd32(cpu, _vbase.wrapping_add({off})) else {bail}; cpu.s[{sr}] = _vv;");
                }
                if wback {
                    let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _vbase.wrapping_add({bytes});");
                }
            }
        }
        InsnKind::Vstmia { rn, first_reg, words, double, wback } => {
            let s_base = if double { (first_reg as usize) * 2 } else { first_reg as usize };
            let n = words as usize;
            if n == 0 || s_base + n > 32 {
                let _ = writeln!(out, "{pfx}cpu.steps += {steps_so_far}; cpu.r[15] = 0x{pc:08x}; cpu.exit_reason = EXIT_UNLIFTED_PC; return EXIT_UNLIFTED_PC;");
            } else {
                let bytes = (n * 4) as u32;
                let _ = writeln!(out, "{pfx}let _vbase = cpu.r[{rn}];");
                for i in 0..n {
                    let sr = s_base + i;
                    let off = (i * 4) as u32;
                    let _ = writeln!(out, "{pfx}if !wr32(cpu, _vbase.wrapping_add({off}), cpu.s[{sr}]) {bail};");
                }
                if wback {
                    let _ = writeln!(out, "{pfx}cpu.r[{rn}] = _vbase.wrapping_add({bytes});");
                }
            }
        }
        InsnKind::VmsrFpscr { .. } => {
            // FPSCR flags are not tracked on CpuState; emit a harmless no-op.
            let _ = writeln!(out, "{pfx}let _ = ();");
        }
    }
}

fn emit_load(out: &mut String, pfx: &str, size: MemSize, rt: u8, addr: &str, bail: &str) {
    match size {
        MemSize::B => { let _ = writeln!(out, "{pfx}let Some(_v) = rd8(cpu, {addr}) else {bail}; cpu.r[{rt}] = _v;"); }
        MemSize::Sb => { let _ = writeln!(out, "{pfx}let Some(_v) = rd8(cpu, {addr}) else {bail}; cpu.r[{rt}] = ((_v as u8) as i8) as i32 as u32;"); }
        MemSize::H => { let _ = writeln!(out, "{pfx}let Some(_v) = rd16(cpu, {addr}) else {bail}; cpu.r[{rt}] = _v;"); }
        MemSize::Sh => { let _ = writeln!(out, "{pfx}let Some(_v) = rd16(cpu, {addr}) else {bail}; cpu.r[{rt}] = ((_v as u16) as i16) as i32 as u32;"); }
        MemSize::W => { let _ = writeln!(out, "{pfx}let Some(_v) = rd32(cpu, {addr}) else {bail}; cpu.r[{rt}] = _v;"); }
    }
}

fn emit_store(out: &mut String, pfx: &str, size: MemSize, rt: u8, addr: &str, bail: &str) {
    match size {
        MemSize::B | MemSize::Sb => { let _ = writeln!(out, "{pfx}if !wr8(cpu, {addr}, cpu.r[{rt}]) {bail}"); }
        MemSize::H | MemSize::Sh => { let _ = writeln!(out, "{pfx}if !wr16(cpu, {addr}, cpu.r[{rt}]) {bail}"); }
        MemSize::W => { let _ = writeln!(out, "{pfx}if !wr32(cpu, {addr}, cpu.r[{rt}]) {bail}"); }
    }
}
