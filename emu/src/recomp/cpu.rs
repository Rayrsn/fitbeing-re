//! Pure-Rust ARMv7-M (Cortex-M4F) architectural state, inline SharedBus memory ops,
//! and exact NZCV / shift helpers shared by both the lifted Rust emitter and differential tests.

#![allow(dead_code)]

pub const SRAM_BASE: u32 = 0x2ff0_0000;
pub const SRAM_SIZE: u32 = 2 * 1024 * 1024;
pub const PSRAM_BASE: u32 = 0x3800_0000;
pub const PSRAM_SIZE: u32 = 8 * 1024 * 1024;
pub const FLASH_BASE: u32 = 0x1000_0000;
pub const NOR_XIP_BASE: u32 = 0x1200_0000;

pub const EXIT_OK: u32 = 0;
pub const EXIT_UNLIFTED_PC: u32 = 1;
pub const EXIT_MMIO: u32 = 2;
pub const EXIT_BUDGET: u32 = 3;
pub const EXIT_WFI: u32 = 4;
pub const EXIT_RETURN: u32 = 5;
pub const EXIT_TRAP: u32 = 6;
pub const EXIT_SVC: u32 = 7;
pub const EXIT_ROM_CALL: u32 = 8;

/// Flat C-ABI CPU state passed to generated pure-Rust lifted functions.
#[repr(C)]
pub struct CpuState {
    pub r: [u32; 16],
    pub n: u32,
    pub z: u32,
    pub c: u32,
    pub v: u32,
    pub primask: u32,
    pub basepri: u32,
    pub control: u32,
    pub msp: u32,
    pub psp: u32,
    /// Pending IT block state (same encoding as EPSR.IT[7:0]).
    pub it_state: u32,
    pub steps: u64,
    pub budget: u64,
    pub exit_reason: u32,
    pub fault_addr: u32,
    pub sram: *mut u8,
    pub psram: *mut u8,
    pub flash: *const u8,
    pub flash_len: usize,
    pub nor: *const u8,
    pub nor_len: usize,
    pub host_ctx: *mut std::ffi::c_void,
    /// Returns 1 if `[addr..addr+size]` was handled as MMIO/SCS and written to `*out`, 0 otherwise.
    pub mmio_read: Option<extern "C" fn(*mut std::ffi::c_void, u32, u32, usize, *mut u32) -> u32>,
    /// Returns 1 if `[addr..addr+size]` was handled as MMIO/SCS, 0 otherwise.
    pub mmio_write: Option<extern "C" fn(*mut std::ffi::c_void, u32, u32, usize, u32) -> u32>,
}

impl CpuState {
    #[inline(always)]
    pub fn apsr(&self) -> u32 {
        (self.n << 31) | (self.z << 30) | (self.c << 29) | (self.v << 28)
    }

    #[inline(always)]
    pub fn set_apsr(&mut self, apsr: u32) {
        self.n = (apsr >> 31) & 1;
        self.z = (apsr >> 30) & 1;
        self.c = (apsr >> 29) & 1;
        self.v = (apsr >> 28) & 1;
    }

    #[inline(always)]
    pub fn set_nz(&mut self, res: u32) {
        self.n = res >> 31;
        self.z = (res == 0) as u32;
    }

    #[inline(always)]
    pub fn set_nzc(&mut self, res: u32, carry: u32) {
        self.n = res >> 31;
        self.z = (res == 0) as u32;
        self.c = carry & 1;
    }

    /// `a + b + carry_in` with exact ARMv7-M N, Z, C, V flags.
    #[inline(always)]
    pub fn add_with_carry(&mut self, a: u32, b: u32, carry_in: u32, update_flags: bool) -> u32 {
        let sum_u = (a as u64) + (b as u64) + ((carry_in & 1) as u64);
        let res = sum_u as u32;
        if update_flags {
            let sum_s = (a as i32 as i64) + (b as i32 as i64) + ((carry_in & 1) as i64);
            self.n = res >> 31;
            self.z = (res == 0) as u32;
            self.c = ((sum_u >> 32) != 0) as u32;
            self.v = ((sum_s < i32::MIN as i64) || (sum_s > i32::MAX as i64)) as u32;
        }
        res
    }

    /// `a - b` (exact `add_with_carry(a, !b, 1)`).
    #[inline(always)]
    pub fn sub_flags(&mut self, a: u32, b: u32, update_flags: bool) -> u32 {
        self.add_with_carry(a, !b, 1, update_flags)
    }

    /// `a - b - (1 - C)` (ARM `SBC`/`SBCS`).
    #[inline(always)]
    pub fn sbc_flags(&mut self, a: u32, b: u32, update_flags: bool) -> u32 {
        self.add_with_carry(a, !b, self.c, update_flags)
    }

    /// Evaluates an ARM condition code `0..=15`.
    #[inline(always)]
    pub fn cond_pass(&self, cond: u8) -> bool {
        match cond & 0xf {
            0x0 => self.z == 1,                                 // EQ
            0x1 => self.z == 0,                                 // NE
            0x2 => self.c == 1,                                 // CS/HS
            0x3 => self.c == 0,                                 // CC/LO
            0x4 => self.n == 1,                                 // MI
            0x5 => self.n == 0,                                 // PL
            0x6 => self.v == 1,                                 // VS
            0x7 => self.v == 0,                                 // VC
            0x8 => self.c == 1 && self.z == 0,                  // HI
            0x9 => self.c == 0 || self.z == 1,                  // LS
            0xa => self.n == self.v,                            // GE
            0xb => self.n != self.v,                            // LT
            0xc => self.z == 0 && self.n == self.v,             // GT
            0xd => self.z == 1 || self.n != self.v,             // LE
            _ => true,                                          // AL
        }
    }

    #[inline(always)]
    pub fn shift_c(&self, val: u32, shift_type: u8, n: u32, carry_in: u32) -> (u32, u32) {
        if n == 0 {
            return (val, carry_in & 1);
        }
        match shift_type & 3 {
            0 => {
                // LSL
                if n < 32 {
                    (val << n, (val >> (32 - n)) & 1)
                } else if n == 32 {
                    (0, val & 1)
                } else {
                    (0, 0)
                }
            }
            1 => {
                // LSR
                if n < 32 {
                    (val >> n, (val >> (n - 1)) & 1)
                } else if n == 32 {
                    (0, val >> 31)
                } else {
                    (0, 0)
                }
            }
            2 => {
                // ASR
                if n < 32 {
                    (((val as i32) >> n) as u32, (val >> (n - 1)) & 1)
                } else {
                    let sign = val >> 31;
                    (if sign != 0 { u32::MAX } else { 0 }, sign)
                }
            }
            _ => {
                // ROR
                let k = n & 31;
                if k == 0 {
                    (val, val >> 31)
                } else {
                    let res = val.rotate_right(k);
                    (res, res >> 31)
                }
            }
        }
    }

    #[inline(always)]
    fn resolve_ro(&self, addr: u32, len: u32) -> Option<*const u8> {
        if addr >= SRAM_BASE && addr.wrapping_sub(SRAM_BASE).saturating_add(len) <= SRAM_SIZE {
            return Some(unsafe { self.sram.add((addr - SRAM_BASE) as usize) });
        }
        if addr >= PSRAM_BASE && addr.wrapping_sub(PSRAM_BASE).saturating_add(len) <= PSRAM_SIZE {
            return Some(unsafe { self.psram.add((addr - PSRAM_BASE) as usize) });
        }
        if addr >= FLASH_BASE
            && (addr.wrapping_sub(FLASH_BASE) as usize)
                .checked_add(len as usize)
                .is_some_and(|end| end <= self.flash_len)
        {
            return Some(unsafe { self.flash.add((addr - FLASH_BASE) as usize) });
        }
        if !self.nor.is_null()
            && addr >= NOR_XIP_BASE
            && (addr.wrapping_sub(NOR_XIP_BASE) as usize)
                .checked_add(len as usize)
                .is_some_and(|end| end <= self.nor_len)
        {
            return Some(unsafe { self.nor.add((addr - NOR_XIP_BASE) as usize) });
        }
        None
    }

    #[inline(always)]
    fn resolve_rw(&self, addr: u32, len: u32) -> Option<*mut u8> {
        if addr >= SRAM_BASE && addr.wrapping_sub(SRAM_BASE).saturating_add(len) <= SRAM_SIZE {
            return Some(unsafe { self.sram.add((addr - SRAM_BASE) as usize) });
        }
        if addr >= PSRAM_BASE && addr.wrapping_sub(PSRAM_BASE).saturating_add(len) <= PSRAM_SIZE {
            return Some(unsafe { self.psram.add((addr - PSRAM_BASE) as usize) });
        }
        None
    }

    #[inline(always)]
    pub fn rd8(&mut self, addr: u32) -> Result<u32, ()> {
        let Some(p) = self.resolve_ro(addr, 1) else {
            self.exit_reason = EXIT_MMIO;
            self.fault_addr = addr;
            return Err(());
        };
        Ok(unsafe { *p as u32 })
    }

    #[inline(always)]
    pub fn rd16(&mut self, addr: u32) -> Result<u32, ()> {
        let Some(p) = self.resolve_ro(addr, 2) else {
            self.exit_reason = EXIT_MMIO;
            self.fault_addr = addr;
            return Err(());
        };
        Ok(unsafe { (p as *const u16).read_unaligned().to_le() as u32 })
    }

    #[inline(always)]
    pub fn rd32(&mut self, addr: u32) -> Result<u32, ()> {
        let Some(p) = self.resolve_ro(addr, 4) else {
            self.exit_reason = EXIT_MMIO;
            self.fault_addr = addr;
            return Err(());
        };
        Ok(unsafe { (p as *const u32).read_unaligned().to_le() })
    }

    #[inline(always)]
    pub fn wr8(&mut self, addr: u32, val: u32) -> Result<(), ()> {
        let Some(p) = self.resolve_rw(addr, 1) else {
            self.exit_reason = EXIT_MMIO;
            self.fault_addr = addr;
            return Err(());
        };
        unsafe { *p = val as u8 };
        Ok(())
    }

    #[inline(always)]
    pub fn wr16(&mut self, addr: u32, val: u32) -> Result<(), ()> {
        let Some(p) = self.resolve_rw(addr, 2) else {
            self.exit_reason = EXIT_MMIO;
            self.fault_addr = addr;
            return Err(());
        };
        unsafe { (p as *mut u16).write_unaligned((val as u16).to_le()) };
        Ok(())
    }

    #[inline(always)]
    pub fn wr32(&mut self, addr: u32, val: u32) -> Result<(), ()> {
        let Some(p) = self.resolve_rw(addr, 4) else {
            self.exit_reason = EXIT_MMIO;
            self.fault_addr = addr;
            return Err(());
        };
        unsafe { (p as *mut u32).write_unaligned(val.to_le()) };
        Ok(())
    }
}
