//! Actions ATS3085S MMIO register map & display geometry constants.

#![allow(dead_code)]

pub const FB_WIDTH: usize = 466;
pub const FB_HEIGHT: usize = 466;
pub const FB_STRIDE_PX: usize = FB_WIDTH;
pub const FB_STRIDE_BYTES: usize = FB_WIDTH * 2;
pub const PSRAM_FB_ADDR: usize = 0x3800_0000;
pub const PSRAM_BACK_ADDR: usize = 0x3808_0000;
pub const PSRAM_PREV_ADDR: usize = 0x3810_0000;
pub const PSRAM_BG_CACHE_ADDR: usize = 0x3818_0000; // 4 x 0x0008_0000 slots in 8 MiB PSRAM
pub const SRAM_SCRATCH_ROW: usize = 0x2ff0_4000;

/// Actions SDMA channel 2 (`dma2d_lite_acts` @ `0x4007_8200`).
pub const SDMA2_CTL: *mut u32 = 0x4007_8200 as *mut u32;
pub const SDMA2_START: *mut u32 = 0x4007_8204 as *mut u32;
pub const SDMA2_SRC: *mut u32 = 0x4007_8208 as *mut u32;
pub const SDMA2_DST: *mut u32 = 0x4007_8210 as *mut u32;
pub const SDMA2_LEN: *mut u32 = 0x4007_8218 as *mut u32;

/// Actions Display Engine (`DE`) solid-fill path (`0x4006_c400`).
pub const DE_FILL_CTL: *mut u32 = 0x4006_c400 as *mut u32;
pub const DE_FILL_SIZE: *mut u32 = 0x4006_c404 as *mut u32;
pub const DE_FILL_DST: *mut u32 = 0x4006_c410 as *mut u32;
pub const DE_FILL_STRIDE: *mut u32 = 0x4006_c414 as *mut u32;
pub const DE_FILL_COLOR: *mut u32 = 0x4006_c438 as *mut u32;

/// Actions RTC (`0x4000_c000`), TIMER0 (`0x4000_c148`), WDT (`0x4000_c200`).
pub const RTC_HMS: *const u32 = 0x4000_c018 as *const u32;
pub const RTC_YMD: *const u32 = 0x4000_c01c as *const u32;
pub const TIMER0_CNT: *const u32 = 0x4000_c148 as *const u32;
pub const WDT_CTL: *mut u32 = 0x4000_c200 as *mut u32;

/// Actions I2C_0 (`0x4004_4000`) connected to CST816T touch controller (`0x15`).
pub const I2C0_TXDAT: *mut u32 = 0x4004_4010 as *mut u32;
pub const I2C0_RXDAT: *const u32 = 0x4004_4014 as *const u32;
pub const I2C0_CMD: *mut u32 = 0x4004_4018 as *mut u32;
pub const I2C0_FIFOCTL: *mut u32 = 0x4004_401c as *mut u32;
pub const I2C0_FIFOSTAT: *const u32 = 0x4004_4020 as *const u32;
pub const I2C0_DATCNT: *mut u32 = 0x4004_4024 as *mut u32;
pub const CST816T_ADDR: u8 = 0x15;

/// Actions GPIO input data & W1C IRQ pending (`0x4006_8230..0x4006_8248`).
pub const GPIOA_IDATA: *const u32 = 0x4006_8230 as *const u32;
pub const GPIOB_IDATA: *const u32 = 0x4006_8234 as *const u32;
pub const GPIOA_IRQ_PD: *mut u32 = 0x4006_8240 as *mut u32;
pub const GPIOB_IRQ_PD: *mut u32 = 0x4006_8244 as *mut u32;

/// Actions PWM controller (`0x4006_0000`, stride `0x100` per channel).
pub const PWM0_CTL: *mut u32 = 0x4006_0000 as *mut u32;
pub const PWM0_HIGH: *mut u32 = 0x4006_000c as *mut u32;
pub const PWM0_LOW: *mut u32 = 0x4006_0010 as *mut u32;
pub const PWM1_CTL: *mut u32 = 0x4006_0100 as *mut u32;

/// NVIC interrupt enable registers (`0..=31`, `32..=63`).
pub const NVIC_ISER0: *mut u32 = 0xe000_e100 as *mut u32;
pub const NVIC_ISER1: *mut u32 = 0xe000_e104 as *mut u32;

/// Actions PMUADC battery voltage (`0x4000_4214`), I2C_1 (`0x4004_8000`), UART_1 (`0x4003_c000`).
pub const PMUADC_BATADC: *const u32 = 0x4000_4214 as *const u32;
pub const I2C1_TXDAT: *mut u32 = 0x4004_8010 as *mut u32;
pub const I2C1_RXDAT: *const u32 = 0x4004_8014 as *const u32;
pub const I2C1_CMD: *mut u32 = 0x4004_8018 as *mut u32;
pub const I2C1_FIFOCTL: *mut u32 = 0x4004_801c as *mut u32;
pub const I2C1_DATCNT: *mut u32 = 0x4004_8024 as *mut u32;
pub const LIS2DH12_ADDR: u8 = 0x19;
pub const HX3918_ADDR: u8 = 0x44;
pub const UART1_RXDAT: *const u32 = 0x4003_c008 as *const u32;
pub const UART1_STA: *const u32 = 0x4003_c00c as *const u32;

/// Actions virtual BT HCI mailbox (`0x4000_3020..0x4000_3028`).
pub const BTC_HCI_CMD_ADDR: *mut u32 = 0x4000_3020 as *mut u32;
pub const BTC_HCI_CMD_LEN: *mut u32 = 0x4000_3024 as *mut u32;
pub const BTC_HCI_EVT_ADDR: *mut u32 = 0x4000_3028 as *mut u32;

/// Actions `DAC_0` stereo 16-bit PCM sink (`0x4005_c000`).
pub const DAC0_CTL: *mut u32 = 0x4005_c000 as *mut u32;
pub const DAC0_FIFO_CTL: *mut u32 = 0x4005_c004 as *mut u32;
pub const DAC0_STA: *const u32 = 0x4005_c008 as *const u32;
pub const DAC0_DAT0: *mut u32 = 0x4005_c00c as *mut u32;
