use anyhow::{anyhow, Result};
use unicorn_engine::unicorn_const::Prot;
use unicorn_engine::{RegisterARM, Unicorn};

pub const ROM_BASE: u64 = 0x0000_0000;
pub const ROM_SIZE: u64 = 64 * 1024;
pub const ROM_TABLE_BASE: u64 = 0x0000_7000;
pub const ROM_TABLE_ENTRIES: usize = 128;
pub const ROM_STUB_BASE: u64 = 0x0000_8000;
pub const ROM_STUB_END: u64 = ROM_STUB_BASE + (ROM_TABLE_ENTRIES as u64) * 4;

const MAX_MEMSET_LEN: usize = 2 * 1024 * 1024;

/// Maps a virtual ATS3085S Mask ROM at `0x0000_0000..0x0001_0000`.
///
/// Populates 128 function pointers at `0x0000_7000` pointing to 4-byte Thumb-2
/// `bx lr; nop` trampolines at `0x0000_8000 + idx * 4`.
pub fn install_virtual_rom(uc: &mut Unicorn<'static, ()>) -> Result<()> {
    uc.mem_map(ROM_BASE, ROM_SIZE, Prot::READ | Prot::EXEC)
        .map_err(|e| anyhow!("mem_map Mask ROM failed: {e:?}"))?;

    let mut table = Vec::with_capacity(ROM_TABLE_ENTRIES * 4);
    let mut stubs = Vec::with_capacity(ROM_TABLE_ENTRIES * 4);
    for idx in 0..ROM_TABLE_ENTRIES {
        let stub_ptr = ((ROM_STUB_BASE as u32) + (idx as u32) * 4) | 1;
        table.extend_from_slice(&stub_ptr.to_le_bytes());
        // Thumb-2: `bx lr` (0x4770), `nop` (0xbf00)
        stubs.extend_from_slice(&[0x70, 0x47, 0x00, 0xbf]);
    }

    uc.mem_write(ROM_TABLE_BASE, &table)
        .map_err(|e| anyhow!("mem_write Mask ROM pointer table failed: {e:?}"))?;
    uc.mem_write(ROM_STUB_BASE, &stubs)
        .map_err(|e| anyhow!("mem_write Mask ROM stubs failed: {e:?}"))?;
    Ok(())
}

/// Executes a virtual Mask ROM stub when PC enters `ROM_STUB_BASE..ROM_STUB_END`.
pub fn handle_rom_stub(uc: &mut Unicorn<()>, stub_addr: u64) -> String {
    let slot_addr = ROM_TABLE_BASE + (stub_addr - ROM_STUB_BASE);
    let r0 = uc.reg_read(RegisterARM::R0).unwrap_or(0) as u32;
    let r1 = uc.reg_read(RegisterARM::R1).unwrap_or(0) as u32;
    let r2 = uc.reg_read(RegisterARM::R2).unwrap_or(0) as u32;
    let _r3 = uc.reg_read(RegisterARM::R3).unwrap_or(0) as u32;
    let lr = uc.reg_read(RegisterARM::LR).unwrap_or(0) as u32;

    match slot_addr {
        0x0000_7074 => {
            let val = (r1 & 0xff) as u8;
            let len = (r2 as usize).min(MAX_MEMSET_LEN);
            if len > 0 {
                let buf = vec![val; len];
                let _ = uc.mem_write(r0 as u64, &buf);
            }
            format!(
                "[ROM] memset(dst=0x{r0:08x}, val=0x{:02x}, len=0x{r2:x}) lr=0x{lr:08x}",
                r1 & 0xff
            )
        }
        _ => {
            let _ = uc.reg_write(RegisterARM::R0, 0);
            format!(
                "[ROM] stub 0x{slot_addr:08x}(r0=0x{r0:08x}, r1=0x{r1:08x}, r2=0x{r2:08x}) lr=0x{lr:08x} -> 0"
            )
        }
    }
}
