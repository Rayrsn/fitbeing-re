//! Minimal Actions ATS3085S hardware abstraction layer (verified against `emu/src/mmio.rs`
//! and `emu/src/rom/mod.rs`).

#![allow(dead_code)]

pub const FB_WIDTH: usize = 466;
pub const FB_HEIGHT: usize = 466;
pub const PSRAM_FB_ADDR: usize = 0x3800_0000;
pub const PSRAM_UNCACHED_FB_ADDR: usize = 0x3400_0000;
pub const SRAM_SCRATCH_ROW: usize = 0x2ff0_4000;

/// Actions SDMA channel 2 (`dma2d_lite_acts` @ `0x4007_8200`) registers.
pub const SDMA2_CTL: *mut u32 = 0x4007_8200 as *mut u32;
pub const SDMA2_START: *mut u32 = 0x4007_8204 as *mut u32;
pub const SDMA2_SRC: *mut u32 = 0x4007_8208 as *mut u32;
pub const SDMA2_DST: *mut u32 = 0x4007_8210 as *mut u32;
pub const SDMA2_LEN: *mut u32 = 0x4007_8218 as *mut u32;

/// Actions Display Engine (`DE`) registers.
pub const DE_FILL_DST: *mut u32 = 0x4006_c408 as *mut u32;
pub const DE_FILL_STRIDE: *mut u32 = 0x4006_c40c as *mut u32;
pub const DE_FILL_SIZE: *mut u32 = 0x4006_c410 as *mut u32;
pub const DE_FILL_COLOR: *mut u32 = 0x4006_c414 as *mut u32;
pub const DE_FILL_CTL: *mut u32 = 0x4006_c400 as *mut u32;

/// Actions `p_spinor_api` table pointer stored in Mask ROM at `0x0000_01a4`.
pub const SPINOR_API_PTR: *const *const u32 = 0x0000_01a4 as *const *const u32;

/// SPI NOR partition offsets (from real `ACPT` table @ `0x0000_1000`).
pub const PART_FW0_BOOT: u32 = 0x0000_0000;
pub const PART_FW0_PARA: u32 = 0x0000_1000;
pub const PART_FW0_REC: u32 = 0x0000_4000;
pub const PART_FW0_SYS: u32 = 0x0002_4000;
pub const PART_FW0_SDFS: u32 = 0x0023_4000;
pub const PART_NVRAM_US: u32 = 0x0024_1000;
pub const PART_RES_A: u32 = 0x002c_3000;
pub const PART_FONT: u32 = 0x0058_0000;
pub const PART_UDISK: u32 = 0x0084_0000;
pub const PART_USER: u32 = 0x00b4_0000;

#[inline(always)]
pub const fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) & 0xf8) << 8) | (((g as u16) & 0xfc) << 3) | ((b as u16) >> 3)
}

#[inline(always)]
pub unsafe fn sdma2_copy(src: u32, dst: u32, len: u32) {
    SDMA2_CTL.write_volatile(0);
    SDMA2_SRC.write_volatile(src);
    SDMA2_DST.write_volatile(dst);
    SDMA2_LEN.write_volatile(len);
    SDMA2_START.write_volatile(1);
}
