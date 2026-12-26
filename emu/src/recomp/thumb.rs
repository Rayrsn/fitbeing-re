//! Pure-Rust ARMv7-M Thumb-16 & Thumb-32 decoder covering GCC/Zephyr/LVGL firmware code.

#![allow(dead_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftType {
    Lsl = 0,
    Lsr = 1,
    Asr = 2,
    Ror = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AluOp {
    And,
    Eor,
    Sub,
    Rsb,
    Add,
    Adc,
    Sbc,
    Orr,
    Orn,
    Bic,
    Mvn,
    Mov,
    Tst,
    Teq,
    Cmn,
    Cmp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemSize {
    B,
    Sb,
    H,
    Sh,
    W,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsnKind {
    Nop,
    Wfi,
    Barrier,
    /// `alu rd, rn, imm` (when `s=true`, updates flags; `cmp/cmn/tst/teq` discard `rd`).
    AluImm { op: AluOp, s: bool, rd: u8, rn: u8, imm: u32, carry: Option<u32> },
    /// `alu rd, rn, rm <shift> imm5`.
    AluReg { op: AluOp, s: bool, rd: u8, rn: u8, rm: u8, shift: ShiftType, shift_n: u8 },
    /// `lsl/lsr/asr/ror rd, rn, rm`.
    ShiftReg { shift: ShiftType, s: bool, rd: u8, rn: u8, rm: u8 },
    /// `movw rd, imm16` / `movt rd, imm16`.
    Movw { rd: u8, imm: u16 },
    Movt { rd: u8, imm: u16 },
    /// `ld/st rd, [rn, #imm]` with optional index/writeback.
    LoadImm { size: MemSize, rt: u8, rn: u8, imm: i32, index: bool, wback: bool },
    StoreImm { size: MemSize, rt: u8, rn: u8, imm: i32, index: bool, wback: bool },
    /// `ld/st rt, [rn, rm << shift]`.
    LoadReg { size: MemSize, rt: u8, rn: u8, rm: u8, shift: u8 },
    StoreReg { size: MemSize, rt: u8, rn: u8, rm: u8, shift: u8 },
    /// `ldrd rt, rt2, [rn, #imm]` / `strd rt, rt2, [rn, #imm]`.
    Ldrd { rt: u8, rt2: u8, rn: u8, imm: i32, index: bool, wback: bool },
    Strd { rt: u8, rt2: u8, rn: u8, imm: i32, index: bool, wback: bool },
    /// `push {regs}` / `pop {regs}`.
    Push { regs: u16 },
    Pop { regs: u16 },
    /// `ldmia/ldmdb/stmia/stmdb rn(!), {regs}`.
    Ldm { rn: u8, regs: u16, wback: bool, inc: bool },
    Stm { rn: u8, regs: u16, wback: bool, inc: bool },
    /// `b target` (unconditional).
    B { target: u32 },
    /// `b<cond> target`.
    BCond { cond: u8, target: u32 },
    /// `bl target`.
    Bl { target: u32 },
    /// `bx rm` / `blx rm`.
    Bx { rm: u8 },
    Blx { rm: u8 },
    /// `cbz/cbnz rn, target`.
    Cbz { nonzero: bool, rn: u8, target: u32 },
    /// `tbb/tbh [rn, rm]`.
    TableBranch { halfword: bool, rn: u8, rm: u8 },
    /// `it[xyz] cond` (`first_cond` = 4-bit cond, `mask` = 4-bit IT mask).
    It { first_cond: u8, mask: u8 },
    /// `uxtb/uxth/sxtb/sxth rd, rm`.
    Extend { signed: bool, half: bool, rd: u8, rm: u8, rot: u8 },
    /// `ubfx/sbfx rd, rn, lsb, width`.
    BitExtract { signed: bool, rd: u8, rn: u8, lsb: u8, width: u8 },
    /// `bfi rd, rn, lsb, width` (`rn == 15` => `bfc`).
    BitInsert { rd: u8, rn: u8, lsb: u8, width: u8 },
    /// `mul rd, rn, rm`, `mla rd, rn, rm, ra`, `mls rd, rn, rm, ra`.
    Mul { rd: u8, rn: u8, rm: u8 },
    Mla { rd: u8, rn: u8, rm: u8, ra: u8 },
    Mls { rd: u8, rn: u8, rm: u8, ra: u8 },
    /// `umull/smull rdlo, rdhi, rn, rm`.
    MulLong { signed: bool, rdlo: u8, rdhi: u8, rn: u8, rm: u8 },
    /// `udiv/sdiv rd, rn, rm`.
    Div { signed: bool, rd: u8, rn: u8, rm: u8 },
    /// `clz rd, rm`.
    Clz { rd: u8, rm: u8 },
    /// `rev/rev16/revsh/rbit rd, rm` (`mode`: 0=rev, 1=rev16, 2=rbit, 3=revsh).
    Rev { mode: u8, rd: u8, rm: u8 },
    /// `adr rd, target` (`pc_align4 + imm`).
    Adr { rd: u8, target: u32 },
    /// `ldr rd, [pc_align4 + imm]`.
    LdrLit { rt: u8, target: u32, size: MemSize },
    /// `mrs rd, spec` / `msr spec, rn`.
    Mrs { rd: u8, spec: u8 },
    Msr { rn: u8, spec: u8 },
    /// `ldrex[b|h] rt, [rn, #imm]` / `strex[b|h] rd, rt, [rn, #imm]` / `clrex`.
    Ldrex { size: MemSize, rt: u8, rn: u8, imm: u32 },
    Strex { size: MemSize, rd: u8, rt: u8, rn: u8, imm: u32 },
    /// `cpsie/cpsid`.
    Cps { disable: bool, primask: bool, faultmask: bool },
    /// `svc imm8`.
    Svc { imm: u8 },
    /// `vpush {s/d...}` / `vpop {s/d...}` (double=`true` for `d0..d15`, `words` = 32-bit slot count).
    Vpush { first_reg: u8, words: u8, double: bool },
    Vpop { first_reg: u8, words: u8, double: bool },
    /// `vldmia rN[!], {s/d...}` / `vstmia rN[!], {s/d...}` (increment-after).
    Vldmia { rn: u8, first_reg: u8, words: u8, double: bool, wback: bool },
    Vstmia { rn: u8, first_reg: u8, words: u8, double: bool, wback: bool },
    /// `vmsr fpscr, rN`.
    VmsrFpscr { rt: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insn {
    pub pc: u32,
    pub len: u8,
    pub kind: InsnKind,
}

#[inline]
fn sign_ext(val: u32, bits: u32) -> i32 {
    let shift = 32 - bits;
    ((val << shift) as i32) >> shift
}

#[inline]
fn thumb_expand_imm_c(imm12: u32) -> (u32, Option<u32>) {
    let top2 = (imm12 >> 10) & 3;
    if top2 == 0 {
        let mid2 = (imm12 >> 8) & 3;
        let b = imm12 & 0xff;
        let v = match mid2 {
            0 => b,
            1 => (b << 16) | b,
            2 => (b << 24) | (b << 8),
            _ => (b << 24) | (b << 16) | (b << 8) | b,
        };
        (v, None)
    } else {
        let rot = (imm12 >> 7) & 0x1f;
        let unrot = 0x80 | (imm12 & 0x7f);
        let v = unrot.rotate_right(rot);
        (v, Some(v >> 31))
    }
}

#[inline]
fn decode_imm_shift(ty: u32, imm5: u32) -> (ShiftType, u8) {
    match ty & 3 {
        0 => (ShiftType::Lsl, imm5 as u8),
        1 => (ShiftType::Lsr, if imm5 == 0 { 32 } else { imm5 as u8 }),
        2 => (ShiftType::Asr, if imm5 == 0 { 32 } else { imm5 as u8 }),
        _ => (ShiftType::Ror, imm5 as u8), // imm5==0 => RRX, rare
    }
}

/// Decodes one ARMv7-M Thumb instruction at `pc` from `bytes` (length >= 2, or 4 for Thumb-32).
pub fn decode(pc: u32, bytes: &[u8]) -> Result<Insn, u32> {
    if bytes.len() < 2 {
        return Err(pc);
    }
    let hw1 = u16::from_le_bytes([bytes[0], bytes[1]]) as u32;
    let is_t32 = (hw1 >> 11) >= 0x1d;
    if is_t32 {
        if bytes.len() < 4 {
            return Err(pc);
        }
        let hw2 = u16::from_le_bytes([bytes[2], bytes[3]]) as u32;
        let kind = decode_t32(pc, hw1, hw2).ok_or((hw1 << 16) | hw2)?;
        Ok(Insn { pc, len: 4, kind })
    } else {
        let kind = decode_t16(pc, hw1).ok_or(hw1)?;
        Ok(Insn { pc, len: 2, kind })
    }
}

fn decode_t16(pc: u32, hw: u32) -> Option<InsnKind> {
    // 00xxxxxx: shift / add / sub / mov / cmp immediate
    if (hw & 0xc000) == 0x0000 {
        let op = (hw >> 11) & 7;
        let rd = (hw & 7) as u8;
        let rm = ((hw >> 3) & 7) as u8;
        return Some(match op {
            0 => InsnKind::AluReg {
                op: AluOp::Mov, s: true, rd, rn: 0, rm,
                shift: ShiftType::Lsl, shift_n: ((hw >> 6) & 0x1f) as u8,
            },
            1 => {
                let n = (hw >> 6) & 0x1f;
                InsnKind::AluReg {
                    op: AluOp::Mov, s: true, rd, rn: 0, rm,
                    shift: ShiftType::Lsr, shift_n: if n == 0 { 32 } else { n as u8 },
                }
            }
            2 => {
                let n = (hw >> 6) & 0x1f;
                InsnKind::AluReg {
                    op: AluOp::Mov, s: true, rd, rn: 0, rm,
                    shift: ShiftType::Asr, shift_n: if n == 0 { 32 } else { n as u8 },
                }
            }
            3 => {
                let rn = ((hw >> 3) & 7) as u8;
                let imm_rm = ((hw >> 6) & 7) as u8;
                match (hw >> 9) & 3 {
                    0 => InsnKind::AluReg { op: AluOp::Add, s: true, rd, rn, rm: imm_rm, shift: ShiftType::Lsl, shift_n: 0 },
                    1 => InsnKind::AluReg { op: AluOp::Sub, s: true, rd, rn, rm: imm_rm, shift: ShiftType::Lsl, shift_n: 0 },
                    2 => InsnKind::AluImm { op: AluOp::Add, s: true, rd, rn, imm: imm_rm as u32, carry: None },
                    _ => InsnKind::AluImm { op: AluOp::Sub, s: true, rd, rn, imm: imm_rm as u32, carry: None },
                }
            }
            4 => InsnKind::AluImm { op: AluOp::Mov, s: true, rd: ((hw >> 8) & 7) as u8, rn: 0, imm: hw & 0xff, carry: None },
            5 => InsnKind::AluImm { op: AluOp::Cmp, s: true, rd: 0, rn: ((hw >> 8) & 7) as u8, imm: hw & 0xff, carry: None },
            6 => InsnKind::AluImm { op: AluOp::Add, s: true, rd: ((hw >> 8) & 7) as u8, rn: ((hw >> 8) & 7) as u8, imm: hw & 0xff, carry: None },
            _ => InsnKind::AluImm { op: AluOp::Sub, s: true, rd: ((hw >> 8) & 7) as u8, rn: ((hw >> 8) & 7) as u8, imm: hw & 0xff, carry: None },
        });
    }

    // 010000: Data-processing register (16 ops)
    if (hw & 0xfc00) == 0x4000 {
        let op = (hw >> 6) & 0xf;
        let rd = (hw & 7) as u8;
        let rm = ((hw >> 3) & 7) as u8;
        return Some(match op {
            0x0 => InsnKind::AluReg { op: AluOp::And, s: true, rd, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0x1 => InsnKind::AluReg { op: AluOp::Eor, s: true, rd, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0x2 => InsnKind::ShiftReg { shift: ShiftType::Lsl, s: true, rd, rn: rd, rm },
            0x3 => InsnKind::ShiftReg { shift: ShiftType::Lsr, s: true, rd, rn: rd, rm },
            0x4 => InsnKind::ShiftReg { shift: ShiftType::Asr, s: true, rd, rn: rd, rm },
            0x5 => InsnKind::AluReg { op: AluOp::Adc, s: true, rd, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0x6 => InsnKind::AluReg { op: AluOp::Sbc, s: true, rd, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0x7 => InsnKind::ShiftReg { shift: ShiftType::Ror, s: true, rd, rn: rd, rm },
            0x8 => InsnKind::AluReg { op: AluOp::Tst, s: true, rd: 0, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0x9 => InsnKind::AluImm { op: AluOp::Rsb, s: true, rd, rn: rm, imm: 0, carry: None },
            0xa => InsnKind::AluReg { op: AluOp::Cmp, s: true, rd: 0, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0xb => InsnKind::AluReg { op: AluOp::Cmn, s: true, rd: 0, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0xc => InsnKind::AluReg { op: AluOp::Orr, s: true, rd, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            0xd => InsnKind::Mul { rd, rn: rm, rm: rd },
            0xe => InsnKind::AluReg { op: AluOp::Bic, s: true, rd, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            _ => InsnKind::AluReg { op: AluOp::Mvn, s: true, rd, rn: 0, rm, shift: ShiftType::Lsl, shift_n: 0 },
        });
    }

    // 010001: Special data & branch exchange
    if (hw & 0xfc00) == 0x4400 {
        let op = (hw >> 8) & 3;
        let rd = (((hw >> 4) & 8) | (hw & 7)) as u8;
        let rm = ((hw >> 3) & 0xf) as u8;
        return Some(match op {
            0 => InsnKind::AluReg { op: AluOp::Add, s: false, rd, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            1 => InsnKind::AluReg { op: AluOp::Cmp, s: true, rd: 0, rn: rd, rm, shift: ShiftType::Lsl, shift_n: 0 },
            2 => InsnKind::AluReg { op: AluOp::Mov, s: false, rd, rn: 0, rm, shift: ShiftType::Lsl, shift_n: 0 },
            _ => {
                if (hw & 0x80) != 0 {
                    InsnKind::Blx { rm }
                } else {
                    InsnKind::Bx { rm }
                }
            }
        });
    }

    // 01001: LDR (literal)
    if (hw & 0xf800) == 0x4800 {
        let rt = ((hw >> 8) & 7) as u8;
        let target = ((pc + 4) & !3).wrapping_add((hw & 0xff) * 4);
        return Some(InsnKind::LdrLit { rt, target, size: MemSize::W });
    }

    // 0101: Load/store register offset
    if (hw & 0xf000) == 0x5000 {
        let op = (hw >> 9) & 7;
        let rt = (hw & 7) as u8;
        let rn = ((hw >> 3) & 7) as u8;
        let rm = ((hw >> 6) & 7) as u8;
        return Some(match op {
            0 => InsnKind::StoreReg { size: MemSize::W, rt, rn, rm, shift: 0 },
            1 => InsnKind::StoreReg { size: MemSize::H, rt, rn, rm, shift: 0 },
            2 => InsnKind::StoreReg { size: MemSize::B, rt, rn, rm, shift: 0 },
            3 => InsnKind::LoadReg { size: MemSize::Sb, rt, rn, rm, shift: 0 },
            4 => InsnKind::LoadReg { size: MemSize::W, rt, rn, rm, shift: 0 },
            5 => InsnKind::LoadReg { size: MemSize::H, rt, rn, rm, shift: 0 },
            6 => InsnKind::LoadReg { size: MemSize::B, rt, rn, rm, shift: 0 },
            _ => InsnKind::LoadReg { size: MemSize::Sh, rt, rn, rm, shift: 0 },
        });
    }

    // 011: STR/LDR/STRB/LDRB imm5
    if (hw & 0xe000) == 0x6000 {
        let rt = (hw & 7) as u8;
        let rn = ((hw >> 3) & 7) as u8;
        let imm5 = (hw >> 6) & 0x1f;
        let is_byte = (hw & 0x1000) != 0;
        let is_load = (hw & 0x0800) != 0;
        let (size, imm) = if is_byte { (MemSize::B, imm5 as i32) } else { (MemSize::W, (imm5 * 4) as i32) };
        return Some(if is_load {
            InsnKind::LoadImm { size, rt, rn, imm, index: true, wback: false }
        } else {
            InsnKind::StoreImm { size, rt, rn, imm, index: true, wback: false }
        });
    }

    // 1000: STRH/LDRH imm5
    if (hw & 0xf000) == 0x8000 {
        let rt = (hw & 7) as u8;
        let rn = ((hw >> 3) & 7) as u8;
        let imm = (((hw >> 6) & 0x1f) * 2) as i32;
        return Some(if (hw & 0x0800) != 0 {
            InsnKind::LoadImm { size: MemSize::H, rt, rn, imm, index: true, wback: false }
        } else {
            InsnKind::StoreImm { size: MemSize::H, rt, rn, imm, index: true, wback: false }
        });
    }

    // 1001: STR/LDR SP-relative
    if (hw & 0xf000) == 0x9000 {
        let rt = ((hw >> 8) & 7) as u8;
        let imm = ((hw & 0xff) * 4) as i32;
        return Some(if (hw & 0x0800) != 0 {
            InsnKind::LoadImm { size: MemSize::W, rt, rn: 13, imm, index: true, wback: false }
        } else {
            InsnKind::StoreImm { size: MemSize::W, rt, rn: 13, imm, index: true, wback: false }
        });
    }

    // 1010: ADR / ADD SP, imm8
    if (hw & 0xf000) == 0xa000 {
        let rd = ((hw >> 8) & 7) as u8;
        let imm = (hw & 0xff) * 4;
        return Some(if (hw & 0x0800) != 0 {
            InsnKind::AluImm { op: AluOp::Add, s: false, rd, rn: 13, imm, carry: None }
        } else {
            let target = ((pc + 4) & !3).wrapping_add(imm);
            InsnKind::Adr { rd, target }
        });
    }

    // 1011: Miscellaneous 16-bit
    if (hw & 0xf000) == 0xb000 {
        // ADD/SUB SP, imm7
        if (hw & 0xff00) == 0xb000 {
            let imm = (hw & 0x7f) * 4;
            return Some(InsnKind::AluImm {
                op: if (hw & 0x80) != 0 { AluOp::Sub } else { AluOp::Add },
                s: false, rd: 13, rn: 13, imm, carry: None,
            });
        }
        // CBZ / CBNZ
        if (hw & 0xf500) == 0xb100 {
            let nonzero = (hw & 0x0800) != 0;
            let i = (hw >> 9) & 1;
            let imm5 = (hw >> 3) & 0x1f;
            let imm = (i << 6) | (imm5 << 1);
            let rn = (hw & 7) as u8;
            return Some(InsnKind::Cbz { nonzero, rn, target: pc.wrapping_add(4 + imm) });
        }
        // SXTH/SXTB/UXTH/UXTB
        if (hw & 0xff00) == 0xb200 {
            let rd = (hw & 7) as u8;
            let rm = ((hw >> 3) & 7) as u8;
            return Some(match (hw >> 6) & 3 {
                0 => InsnKind::Extend { signed: true, half: true, rd, rm, rot: 0 },
                1 => InsnKind::Extend { signed: true, half: false, rd, rm, rot: 0 },
                2 => InsnKind::Extend { signed: false, half: true, rd, rm, rot: 0 },
                _ => InsnKind::Extend { signed: false, half: false, rd, rm, rot: 0 },
            });
        }
        // PUSH / POP
        if (hw & 0xfe00) == 0xb400 {
            let regs = ((hw & 0xff) | if (hw & 0x100) != 0 { 1 << 14 } else { 0 }) as u16;
            return Some(InsnKind::Push { regs });
        }
        if (hw & 0xfe00) == 0xbc00 {
            let regs = ((hw & 0xff) | if (hw & 0x100) != 0 { 1 << 15 } else { 0 }) as u16;
            return Some(InsnKind::Pop { regs });
        }
        // CPS
        if (hw & 0xffe8) == 0xb660 {
            return Some(InsnKind::Cps {
                disable: (hw & 0x10) != 0,
                primask: (hw & 2) != 0,
                faultmask: (hw & 1) != 0,
            });
        }
        // REV / REV16 / REVSH
        if (hw & 0xff00) == 0xba00 {
            let mode = ((hw >> 6) & 3) as u8;
            if mode == 2 {
                return None;
            }
            return Some(InsnKind::Rev { mode, rd: (hw & 7) as u8, rm: ((hw >> 3) & 7) as u8 });
        }
        // IT / Hints (NOP, WFI, etc.)
        if (hw & 0xff00) == 0xbf00 {
            let mask = (hw & 0xf) as u8;
            if mask == 0 {
                let op = (hw >> 4) & 0xf;
                return Some(match op {
                    0x3 => InsnKind::Wfi,
                    _ => InsnKind::Nop,
                });
            }
            return Some(InsnKind::It { first_cond: ((hw >> 4) & 0xf) as u8, mask });
        }
        return None;
    }

    // 1100: STMIA / LDMIA
    if (hw & 0xf000) == 0xc000 {
        let rn = ((hw >> 8) & 7) as u8;
        let regs = (hw & 0xff) as u16;
        return Some(if (hw & 0x0800) != 0 {
            let wback = (regs & (1 << rn)) == 0;
            InsnKind::Ldm { rn, regs, wback, inc: true }
        } else {
            InsnKind::Stm { rn, regs, wback: true, inc: true }
        });
    }

    // 1101: B<cond> / SVC
    if (hw & 0xf000) == 0xd000 {
        let cond = ((hw >> 8) & 0xf) as u8;
        if cond == 0xe {
            return None; // UDF
        }
        if cond == 0xf {
            return Some(InsnKind::Svc { imm: (hw & 0xff) as u8 });
        }
        let off = sign_ext((hw & 0xff) << 1, 9);
        return Some(InsnKind::BCond { cond, target: pc.wrapping_add(4).wrapping_add(off as u32) });
    }

    // 11100: B unconditional
    if (hw & 0xf800) == 0xe000 {
        let off = sign_ext((hw & 0x7ff) << 1, 12);
        return Some(InsnKind::B { target: pc.wrapping_add(4).wrapping_add(off as u32) });
    }

    None
}

fn decode_dp_op(op: u32, rd: u8, s: bool) -> Option<AluOp> {
    Some(match op {
        0x0 => if rd == 15 && s { AluOp::Tst } else { AluOp::And },
        0x1 => AluOp::Bic,
        0x2 => AluOp::Orr,
        0x3 => AluOp::Orn,
        0x4 => if rd == 15 && s { AluOp::Teq } else { AluOp::Eor },
        0x8 => if rd == 15 && s { AluOp::Cmn } else { AluOp::Add },
        0xa => AluOp::Adc,
        0xb => AluOp::Sbc,
        0xd => if rd == 15 && s { AluOp::Cmp } else { AluOp::Sub },
        0xe => AluOp::Rsb,
        _ => return None,
    })
}

fn decode_t32(pc: u32, hw1: u32, hw2: u32) -> Option<InsnKind> {
    let op1 = (hw1 >> 11) & 3;
    let op2 = (hw1 >> 4) & 0x7f;
    let op = (hw2 >> 15) & 1;

    // Branches & miscellaneous control: 11110 ... 1...
    if op1 == 2 && op == 1 {
        let s = (hw1 >> 10) & 1;
        let j1 = (hw2 >> 13) & 1;
        let j2 = (hw2 >> 11) & 1;
        // BL
        if (hw2 & 0xd000) == 0xd000 {
            let i1 = (!(j1 ^ s)) & 1;
            let i2 = (!(j2 ^ s)) & 1;
            let imm25 = (s << 24) | (i1 << 23) | (i2 << 22) | ((hw1 & 0x3ff) << 12) | ((hw2 & 0x7ff) << 1);
            let off = sign_ext(imm25, 25);
            return Some(InsnKind::Bl { target: pc.wrapping_add(4).wrapping_add(off as u32) });
        }
        // B.W (unconditional)
        if (hw2 & 0xd000) == 0x9000 {
            let i1 = (!(j1 ^ s)) & 1;
            let i2 = (!(j2 ^ s)) & 1;
            let imm25 = (s << 24) | (i1 << 23) | (i2 << 22) | ((hw1 & 0x3ff) << 12) | ((hw2 & 0x7ff) << 1);
            let off = sign_ext(imm25, 25);
            return Some(InsnKind::B { target: pc.wrapping_add(4).wrapping_add(off as u32) });
        }
        // B<cond>.W
        if (hw2 & 0xd000) == 0x8000 {
            let cond = ((hw1 >> 6) & 0xf) as u8;
            if cond < 0xe {
                let imm21 = (s << 20) | (j2 << 19) | (j1 << 18) | ((hw1 & 0x3f) << 12) | ((hw2 & 0x7ff) << 1);
                let off = sign_ext(imm21, 21);
                return Some(InsnKind::BCond { cond, target: pc.wrapping_add(4).wrapping_add(off as u32) });
            }
            // Barriers / hints / MRS / MSR
            if hw1 == 0xf3bf && (hw2 & 0xff00) == 0x8f00 {
                return Some(InsnKind::Barrier);
            }
            if (hw1 & 0xfff0) == 0xf380 && (hw2 & 0xd000) == 0x8000 {
                return Some(InsnKind::Msr { rn: (hw1 & 0xf) as u8, spec: (hw2 & 0xff) as u8 });
            }
            if hw1 == 0xf3ef && (hw2 & 0xd000) == 0x8000 {
                return Some(InsnKind::Mrs { rd: ((hw2 >> 8) & 0xf) as u8, spec: (hw2 & 0xff) as u8 });
            }
            if hw1 == 0xf3af && (hw2 & 0xff00) == 0x8000 {
                return Some(if (hw2 & 0xff) == 3 { InsnKind::Wfi } else { InsnKind::Nop });
            }
        }
        return None;
    }

    // Data processing (modified immediate): 11110 ... 0... (bit 9 of op2 = 0)
    if op1 == 2 && op == 0 && (hw1 & 0x0200) == 0 {
        let dp = (hw1 >> 5) & 0xf;
        let s = (hw1 & 0x0010) != 0;
        let rn = (hw1 & 0xf) as u8;
        let rd = ((hw2 >> 8) & 0xf) as u8;
        let imm12 = (((hw1 >> 10) & 1) << 11) | (((hw2 >> 12) & 7) << 8) | (hw2 & 0xff);
        let (imm, carry) = thumb_expand_imm_c(imm12);
        let mut aop = decode_dp_op(dp, rd, s)?;
        if rn == 15 && (aop == AluOp::Orr || aop == AluOp::Orn) {
            aop = if aop == AluOp::Orr { AluOp::Mov } else { AluOp::Mvn };
        }
        return Some(InsnKind::AluImm { op: aop, s, rd, rn, imm, carry });
    }

    // Data processing (plain binary immediate): MOVW, MOVT, ADDW, SUBW, UBFX, SBFX, BFI, BFC, ADR
    if op1 == 2 && op == 0 && (hw1 & 0x0200) != 0 {
        let op_pb = (hw1 >> 4) & 0x1f;
        let rn = (hw1 & 0xf) as u8;
        let rd = ((hw2 >> 8) & 0xf) as u8;
        let i = (hw1 >> 10) & 1;
        let imm3 = (hw2 >> 12) & 7;
        let imm8 = hw2 & 0xff;
        let imm12 = (i << 11) | (imm3 << 8) | imm8;
        let imm16 = ((hw1 & 0xf) << 12) | imm12;
        return match op_pb {
            0x00 => {
                if rn == 15 {
                    Some(InsnKind::Adr { rd, target: ((pc + 4) & !3).wrapping_add(imm12) })
                } else {
                    Some(InsnKind::AluImm { op: AluOp::Add, s: false, rd, rn, imm: imm12, carry: None })
                }
            }
            0x04 => Some(InsnKind::Movw { rd, imm: imm16 as u16 }),
            0x0a => {
                if rn == 15 {
                    Some(InsnKind::Adr { rd, target: ((pc + 4) & !3).wrapping_sub(imm12) })
                } else {
                    Some(InsnKind::AluImm { op: AluOp::Sub, s: false, rd, rn, imm: imm12, carry: None })
                }
            }
            0x0c => Some(InsnKind::Movt { rd, imm: imm16 as u16 }),
            0x14 | 0x1c => {
                let lsb = ((imm3 << 2) | ((hw2 >> 6) & 3)) as u8;
                let width = ((hw2 & 0x1f) + 1) as u8;
                Some(InsnKind::BitExtract { signed: op_pb == 0x14, rd, rn, lsb, width })
            }
            0x16 => {
                let lsb = ((imm3 << 2) | ((hw2 >> 6) & 3)) as u8;
                let msb = (hw2 & 0x1f) as u8;
                if msb < lsb {
                    return None;
                }
                Some(InsnKind::BitInsert { rd, rn, lsb, width: msb - lsb + 1 })
            }
            _ => None,
        };
    }

    // Load/store multiple: 1110100 ...
    if op1 == 1 && (op2 & 0x64) == 0x00 {
        let l = (hw1 & 0x0010) != 0;
        let w = (hw1 & 0x0020) != 0;
        let opc = (hw1 >> 7) & 3;
        let rn = (hw1 & 0xf) as u8;
        let regs = hw2 as u16;
        if opc == 1 {
            // LDMIA / STMIA
            if l {
                return Some(InsnKind::Ldm { rn, regs, wback: w, inc: true });
            } else {
                return Some(InsnKind::Stm { rn, regs, wback: w, inc: true });
            }
        }
        if opc == 2 {
            // LDMDB / STMDB (includes PUSH.W when !l && rn==13 && w)
            if l {
                return Some(InsnKind::Ldm { rn, regs, wback: w, inc: false });
            } else if rn == 13 && w {
                return Some(InsnKind::Push { regs });
            } else {
                return Some(InsnKind::Stm { rn, regs, wback: w, inc: false });
            }
        }
        return None;
    }

    // Load/store dual & table branch: 1110100 ... (bit 6 = 0, bit 2 = 1)
    if op1 == 1 && (op2 & 0x64) == 0x04 {
        let p = (hw1 & 0x0100) != 0;
        let u = (hw1 & 0x0080) != 0;
        let w = (hw1 & 0x0020) != 0;
        let l = (hw1 & 0x0010) != 0;
        let rn = (hw1 & 0xf) as u8;
        // TBB / TBH (`1110_1000_1101_rn 1111_0000_000h_rm`)
        if !p && u && !w && l && (hw2 & 0xffe0) == 0xf000 {
            return Some(InsnKind::TableBranch {
                halfword: (hw2 & 0x10) != 0,
                rn,
                rm: (hw2 & 0xf) as u8,
            });
        }
        // Load/store exclusive & acquire/release: LDREX/STREX, LDREXB/H, STREXB/H, LDA/STL, LDAEX/STLEX
        if !p && u && !w && (hw2 & 0x0f00) == 0x0f00 {
            let op3 = (hw2 >> 4) & 0xf;
            let rt = ((hw2 >> 12) & 0xf) as u8;
            if l {
                let size = match op3 {
                    0x4 | 0x8 | 0xc | 0xe => Some(MemSize::B),
                    0x5 | 0x9 | 0xd | 0xf => Some(MemSize::H),
                    0xa => Some(MemSize::W),
                    _ => None,
                };
                if let Some(size) = size {
                    return Some(InsnKind::Ldrex { size, rt, rn, imm: 0 });
                }
            } else {
                let size = match op3 {
                    0x4 | 0x8 | 0xc => Some(MemSize::B),
                    0x5 | 0x9 | 0xd => Some(MemSize::H),
                    0xa | 0xe => Some(MemSize::W),
                    _ => None,
                };
                if let Some(size) = size {
                    let rd = (hw2 & 0xf) as u8;
                    if op3 == 0x8 || op3 == 0x9 || op3 == 0xa {
                        return Some(InsnKind::StoreImm { size, rt, rn, imm: 0, index: true, wback: false });
                    }
                    return Some(InsnKind::Strex { size, rd, rt, rn, imm: 0 });
                }
            }
            if l && (hw2 & 0x0fff) == 0x0f00 {
                return Some(InsnKind::Ldrex { size: MemSize::W, rt, rn, imm: 0 });
            }
        }
        if !p && !u && !w && l && (hw2 & 0x0f00) == 0x0f00 {
            let rt = ((hw2 >> 12) & 0xf) as u8;
            let imm = (hw2 & 0xff) * 4;
            return Some(InsnKind::Ldrex { size: MemSize::W, rt, rn, imm });
        }
        if !p && !u && !w && !l {
            let rt = ((hw2 >> 12) & 0xf) as u8;
            let rd = ((hw2 >> 8) & 0xf) as u8;
            let imm = (hw2 & 0xff) * 4;
            return Some(InsnKind::Strex { size: MemSize::W, rd, rt, rn, imm });
        }
        // LDRD / STRD
        if p || w {
            let imm8 = (hw2 & 0xff) * 4;
            let imm = if u { imm8 as i32 } else { -(imm8 as i32) };
            let rt = ((hw2 >> 12) & 0xf) as u8;
            let rt2 = ((hw2 >> 8) & 0xf) as u8;
            return Some(if l {
                InsnKind::Ldrd { rt, rt2, rn, imm, index: p, wback: w }
            } else {
                InsnKind::Strd { rt, rt2, rn, imm, index: p, wback: w }
            });
        }
        return None;
    }

    // Data processing (shifted register): 1110101 ...
    if op1 == 1 && (op2 & 0x60) == 0x20 {
        let dp = (hw1 >> 5) & 0xf;
        let s = (hw1 & 0x0010) != 0;
        let rn = (hw1 & 0xf) as u8;
        let rm = (hw2 & 0xf) as u8;
        let rd = ((hw2 >> 8) & 0xf) as u8;
        let imm5 = (((hw2 >> 12) & 7) << 2) | ((hw2 >> 6) & 3);
        let (shift, shift_n) = decode_imm_shift((hw2 >> 4) & 3, imm5);
        let mut aop = decode_dp_op(dp, rd, s)?;
        if rn == 15 && (aop == AluOp::Orr || aop == AluOp::Orn) {
            aop = if aop == AluOp::Orr { AluOp::Mov } else { AluOp::Mvn };
        }
        return Some(InsnKind::AluReg { op: aop, s, rd, rn, rm, shift, shift_n });
    }

    // Load/store single data item: 1111100 ... (`op2 & 0x60 == 0x00`, bit 4 = sign_load / wait: bit 8 of hw1!)
    if op1 == 3 && (op2 & 0x60) == 0x00 {
        let size_bits = (hw1 >> 5) & 3;
        let sign_load = (hw1 & 0x0100) != 0;
        let is_load = (hw1 & 0x0010) != 0;
        let u = (hw1 & 0x0080) != 0;
        let rn = (hw1 & 0xf) as u8;
        let rt = ((hw2 >> 12) & 0xf) as u8;
        if size_bits == 3 {
            return None;
        }
        let size = match (size_bits, is_load && sign_load) {
            (0, false) => MemSize::B,
            (0, true) => MemSize::Sb,
            (1, false) => MemSize::H,
            (1, true) => MemSize::Sh,
            _ => MemSize::W,
        };
        // Literal load (rn == 15)
        if is_load && rn == 15 {
            let imm12 = hw2 & 0xfff;
            let base = (pc + 4) & !3;
            let target = if u { base.wrapping_add(imm12) } else { base.wrapping_sub(imm12) };
            return Some(InsnKind::LdrLit { rt, target, size });
        }
        // Unsigned imm12
        if u {
            let imm = (hw2 & 0xfff) as i32;
            return Some(if is_load {
                InsnKind::LoadImm { size, rt, rn, imm, index: true, wback: false }
            } else {
                InsnKind::StoreImm { size, rt, rn, imm, index: true, wback: false }
            });
        }
        // Register offset
        if (hw2 & 0x0fc0) == 0 {
            let rm = (hw2 & 0xf) as u8;
            let shift = ((hw2 >> 4) & 3) as u8;
            return Some(if is_load {
                InsnKind::LoadReg { size, rt, rn, rm, shift }
            } else {
                InsnKind::StoreReg { size, rt, rn, rm, shift }
            });
        }
        // Immediate imm8 with P/U/W (1011.. or 1100..)
        if (hw2 & 0x0800) != 0 && (hw2 & 0x0f00) != 0x0e00 {
            let p = (hw2 & 0x0400) != 0;
            let u8_pos = (hw2 & 0x0200) != 0;
            let w = (hw2 & 0x0100) != 0;
            let imm8 = (hw2 & 0xff) as i32;
            let imm = if u8_pos { imm8 } else { -imm8 };
            return Some(if is_load {
                InsnKind::LoadImm { size, rt, rn, imm, index: p, wback: w }
            } else {
                InsnKind::StoreImm { size, rt, rn, imm, index: p, wback: w }
            });
        }
        return None;
    }

    // Data processing (register): shifts, extend, CLZ, REV
    if op1 == 3 && (op2 & 0x70) == 0x20 {
        let o1 = (hw1 >> 4) & 7;
        let rn = (hw1 & 0xf) as u8;
        let rd = ((hw2 >> 8) & 0xf) as u8;
        let rm = (hw2 & 0xf) as u8;
        let o2 = (hw2 >> 4) & 0xf;
        let s = (hw1 & 0x0010) != 0;
        // LSL/LSR/ASR/ROR register
        if (hw2 & 0xf0f0) == 0xf000 && o1 <= 7 {
            let shift = match o1 >> 1 {
                0 => ShiftType::Lsl,
                1 => ShiftType::Lsr,
                2 => ShiftType::Asr,
                _ => ShiftType::Ror,
            };
            return Some(InsnKind::ShiftReg { shift, s, rd, rn, rm });
        }
        // SXT*/UXT*
        if rn == 15 && (hw2 & 0xf0c0) == 0xf080 {
            let rot = (((hw2 >> 4) & 3) * 8) as u8;
            return match o1 {
                0 => Some(InsnKind::Extend { signed: true, half: true, rd, rm, rot }),
                1 => Some(InsnKind::Extend { signed: false, half: true, rd, rm, rot }),
                4 => Some(InsnKind::Extend { signed: true, half: false, rd, rm, rot }),
                5 => Some(InsnKind::Extend { signed: false, half: false, rd, rm, rot }),
                _ => None,
            };
        }
        // REV / REV16 / RBIT / REVSH / CLZ
        if (hw1 & 0xfff0) == 0xfa90 && o2 >= 0x8 && o2 <= 0xb {
            return match o2 {
                0x8 => Some(InsnKind::Rev { mode: 0, rd, rm }),
                0x9 => Some(InsnKind::Rev { mode: 1, rd, rm }),
                0xa => Some(InsnKind::Rev { mode: 2, rd, rm }),
                0xb => Some(InsnKind::Rev { mode: 3, rd, rm }),
                _ => None,
            };
        }
        if (hw1 & 0xfff0) == 0xfab0 && o2 == 0x8 {
            return Some(InsnKind::Clz { rd, rm });
        }
        return None;
    }

    // Multiply / Multiply-Accumulate: 111110110...
    if op1 == 3 && (op2 & 0x78) == 0x30 {
        let o1 = (hw1 >> 4) & 7;
        let rn = (hw1 & 0xf) as u8;
        let ra = ((hw2 >> 12) & 0xf) as u8;
        let rd = ((hw2 >> 8) & 0xf) as u8;
        let rm = (hw2 & 0xf) as u8;
        let o2 = (hw2 >> 4) & 3;
        if o1 == 0 && o2 == 0 {
            return Some(if ra == 15 {
                InsnKind::Mul { rd, rn, rm }
            } else {
                InsnKind::Mla { rd, rn, rm, ra }
            });
        }
        if o1 == 0 && o2 == 1 {
            return Some(InsnKind::Mls { rd, rn, rm, ra });
        }
        return None;
    }

    // Long multiply / divide: 111110111...
    if op1 == 3 && (op2 & 0x78) == 0x38 {
        let o1 = (hw1 >> 4) & 7;
        let rn = (hw1 & 0xf) as u8;
        let rdlo = ((hw2 >> 12) & 0xf) as u8;
        let rdhi = ((hw2 >> 8) & 0xf) as u8;
        let rm = (hw2 & 0xf) as u8;
        let o2 = (hw2 >> 4) & 0xf;
        if o2 == 0 && o1 == 0 {
            return Some(InsnKind::MulLong { signed: true, rdlo, rdhi, rn, rm });
        }
        if o2 == 0 && o1 == 2 {
            return Some(InsnKind::MulLong { signed: false, rdlo, rdhi, rn, rm });
        }
        if o2 == 0xf && o1 == 1 && rdlo == 15 {
            return Some(InsnKind::Div { signed: true, rd: rdhi, rn, rm });
        }
        if o2 == 0xf && o1 == 3 && rdlo == 15 {
            return Some(InsnKind::Div { signed: false, rd: rdhi, rn, rm });
        }
        return None;
    }

    // VFP VPUSH / VPOP (1110_1101_0d10_1101 / 1110_1100_1d11_1101, cp = 101x)
    if (hw1 & 0xffbf) == 0xed2d && (hw2 & 0x0e00) == 0x0a00 {
        let d = ((hw1 >> 6) & 1) as u8;
        let vd = ((hw2 >> 12) & 0xf) as u8;
        let double = (hw2 & 0x0100) != 0;
        let first_reg = if double { (d << 4) | vd } else { (vd << 1) | d };
        let words = (hw2 & 0xff) as u8;
        return Some(InsnKind::Vpush { first_reg, words, double });
    }
    if (hw1 & 0xffbf) == 0xecbd && (hw2 & 0x0e00) == 0x0a00 {
        let d = ((hw1 >> 6) & 1) as u8;
        let vd = ((hw2 >> 12) & 0xf) as u8;
        let double = (hw2 & 0x0100) != 0;
        let first_reg = if double { (d << 4) | vd } else { (vd << 1) | d };
        let words = (hw2 & 0xff) as u8;
        return Some(InsnKind::Vpop { first_reg, words, double });
    }
    // VFP VLDMIA / VSTMIA (1110_1100_1dw1_rrrr / 1110_1100_1dw0_rrrr, cp = 101x)
    if (hw1 & 0xff90) == 0xec90 && (hw2 & 0x0e00) == 0x0a00 {
        let d = ((hw1 >> 6) & 1) as u8;
        let wback = (hw1 & 0x20) != 0;
        let rn = (hw1 & 0xf) as u8;
        let vd = ((hw2 >> 12) & 0xf) as u8;
        let double = (hw2 & 0x0100) != 0;
        let first_reg = if double { (d << 4) | vd } else { (vd << 1) | d };
        let words = (hw2 & 0xff) as u8;
        return Some(InsnKind::Vldmia { rn, first_reg, words, double, wback });
    }
    if (hw1 & 0xff90) == 0xec80 && (hw2 & 0x0e00) == 0x0a00 {
        let d = ((hw1 >> 6) & 1) as u8;
        let wback = (hw1 & 0x20) != 0;
        let rn = (hw1 & 0xf) as u8;
        let vd = ((hw2 >> 12) & 0xf) as u8;
        let double = (hw2 & 0x0100) != 0;
        let first_reg = if double { (d << 4) | vd } else { (vd << 1) | d };
        let words = (hw2 & 0xff) as u8;
        return Some(InsnKind::Vstmia { rn, first_reg, words, double, wback });
    }
    // VFP VMSR FPSCR, rT (`0xeee1`, `hw2 & 0x0fff == 0x0a10`)
    if hw1 == 0xeee1 && (hw2 & 0x0fff) == 0x0a10 {
        let rt = ((hw2 >> 12) & 0xf) as u8;
        return Some(InsnKind::VmsrFpscr { rt });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_vpush_and_vpop_d8() {
        let vpush_bytes = [0x2d, 0xed, 0x02, 0x8b]; // real v1.0.6 @ 0x1016_9dca
        let insn = decode(0x1016_9dca, &vpush_bytes).expect("decode vpush {d8}");
        assert_eq!(insn.len, 4);
        assert_eq!(insn.kind, InsnKind::Vpush { first_reg: 8, words: 2, double: true });

        let vpop_bytes = [0xbd, 0xec, 0x02, 0x8b];
        let insn2 = decode(0x1016_9e00, &vpop_bytes).expect("decode vpop {d8}");
        assert_eq!(insn2.len, 4);
        assert_eq!(insn2.kind, InsnKind::Vpop { first_reg: 8, words: 2, double: true });
    }

    #[test]
    fn decodes_vldmia_vstmia_and_vmsr_fpscr() {
        // Real v1.0.6 z_arm_pendsv @ 0x1000_1200: vldmia r0, {s16..s31}
        let vldm = decode(0x1000_1200, &[0x90, 0xec, 0x10, 0x8a]).expect("decode vldmia");
        assert_eq!(vldm.len, 4);
        assert_eq!(
            vldm.kind,
            InsnKind::Vldmia { rn: 0, first_reg: 16, words: 16, double: false, wback: false }
        );
        // Matching vstmia r0!, {s16..s31}
        let vstm = decode(0x1000_1180, &[0xa0, 0xec, 0x10, 0x8a]).expect("decode vstmia");
        assert_eq!(vstm.len, 4);
        assert_eq!(
            vstm.kind,
            InsnKind::Vstmia { rn: 0, first_reg: 16, words: 16, double: false, wback: true }
        );
        // Real v1.0.6 z_arm_pendsv @ 0x1000_11f6: vmsr fpscr, r3
        let vmsr = decode(0x1000_11f6, &[0xe1, 0xee, 0x10, 0x3a]).expect("decode vmsr fpscr");
        assert_eq!(vmsr.len, 4);
        assert_eq!(vmsr.kind, InsnKind::VmsrFpscr { rt: 3 });
    }
}
