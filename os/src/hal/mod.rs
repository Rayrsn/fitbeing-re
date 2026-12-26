//! Clean-room Actions ATS3085S hardware abstraction layer for `krono-os`.
//! Uses only documented MMIO register addresses and zero assets from stock dumps.

pub mod drivers;
pub mod regs;

pub use drivers::*;
pub use regs::*;
