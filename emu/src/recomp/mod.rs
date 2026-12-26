//! Pure-Rust ARMv7-M (Thumb-2 -> Rust) static recompiler.
//!
//! Zero copyrighted firmware bytes live in git: `discover_cfg` and `emit_rust_module` lift
//! unmodified firmware functions directly from the user's loaded `OtaImage` into native
//! LLVM-optimized Rust operating zero-copy over `SharedBus`.

pub mod cpu;
pub mod emit;
pub mod runtime;
pub mod thumb;

#[cfg(test)]
mod tests;
