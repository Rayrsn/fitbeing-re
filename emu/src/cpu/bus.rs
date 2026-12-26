use crate::ota::{FLASH_BASE, SRAM_BASE};
use anyhow::{anyhow, Result};
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::ptr::NonNull;
use std::sync::Arc;

pub(super) const SRAM_SIZE: usize = 2 * 1024 * 1024;
pub(super) const PSRAM_UNCACHED_BASE: u64 = 0x3400_0000;
pub(super) const PSRAM_BASE: u64 = 0x3800_0000;
pub(super) const PSRAM_SIZE: usize = 8 * 1024 * 1024;
pub(super) const NOR_XIP_BASE: u64 = 0x1200_0000;
pub(super) const FLASH_SIZE: usize = 4 * 1024 * 1024;

/// 4 KiB page-aligned zeroed host memory block suitable for Unicorn `uc.mem_map_ptr`
/// and shared asynchronous access by the `krono-gpu-de` hardware engine thread.
pub(super) struct AlignedMem {
    ptr: NonNull<u8>,
    len: usize,
    layout: Layout,
}

// Safety: callers coordinate access with hardware-accurate completion fences
// (`GpuEngine::wait_seq` with Acquire/Release ordering before the M4F observes DMA/DE IRQs).
unsafe impl Send for AlignedMem {}
unsafe impl Sync for AlignedMem {}

impl AlignedMem {
    pub(super) fn new_zeroed(len: usize) -> Result<Self> {
        let layout = Layout::from_size_align(len, 4096)
            .map_err(|e| anyhow!("invalid aligned layout ({len}): {e}"))?;
        let raw = unsafe { alloc_zeroed(layout) };
        let ptr = NonNull::new(raw).ok_or_else(|| anyhow!("OOM allocating {len} bytes"))?;
        Ok(Self { ptr, len, layout })
    }

    #[inline]
    pub(super) fn as_mut_ptr(&self) -> *mut u8 {
        self.ptr.as_ptr()
    }

    #[inline]
    unsafe fn read_range(&self, off: usize, dst: &mut [u8]) -> bool {
        if off.checked_add(dst.len()).map_or(true, |end| end > self.len) {
            return false;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(self.ptr.as_ptr().add(off), dst.as_mut_ptr(), dst.len());
        }
        true
    }

    #[inline]
    unsafe fn write_range(&self, off: usize, src: &[u8]) -> bool {
        if off.checked_add(src.len()).map_or(true, |end| end > self.len) {
            return false;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(src.as_ptr(), self.ptr.as_ptr().add(off), src.len());
        }
        true
    }
}

impl Drop for AlignedMem {
    fn drop(&mut self) {
        unsafe {
            dealloc(self.ptr.as_ptr(), self.layout);
        }
    }
}

/// Shared physical memory bus of the emulated ATS3085S SoC:
/// - `sram` (2 MiB @ `0x2ff0_0000`) — host-backed in Unicorn via `mem_map_ptr`
/// - `psram` (8 MiB @ `0x3800_0000`, aliased coherently at `0x3400_0000`) — via `mem_map_ptr`
/// - `flash_ro` (read-only snapshot of Flash XIP @ `0x1000_0000`)
/// - `nor` (optional coherent 16 MiB SPI NOR XIP @ `0x1200_0000` — via `mem_map_ptr`)
#[derive(Clone)]
pub(super) struct SharedBus {
    pub(super) sram: Arc<AlignedMem>,
    pub(super) psram: Arc<AlignedMem>,
    pub(super) flash_ro: Arc<Vec<u8>>,
    pub(super) nor: Option<Arc<AlignedMem>>,
}

impl SharedBus {
    pub(super) fn new(flash_xip: Vec<u8>, nor_data: Option<Vec<u8>>) -> Result<Self> {
        let mut flash = flash_xip;
        if flash.len() > FLASH_SIZE {
            flash.truncate(FLASH_SIZE);
        }
        let nor = if let Some(bytes) = nor_data {
            let mem = AlignedMem::new_zeroed(bytes.len().max(4096))?;
            unsafe {
                let _ = mem.write_range(0, &bytes);
            }
            Some(Arc::new(mem))
        } else {
            None
        };
        Ok(Self {
            sram: Arc::new(AlignedMem::new_zeroed(SRAM_SIZE)?),
            psram: Arc::new(AlignedMem::new_zeroed(PSRAM_SIZE)?),
            flash_ro: Arc::new(flash),
            nor,
        })
    }

    #[inline]
    pub(super) fn mem_read(&self, addr: u64, dst: &mut [u8]) -> bool {
        if dst.is_empty() {
            return true;
        }
        if addr >= SRAM_BASE && addr < SRAM_BASE + SRAM_SIZE as u64 {
            return unsafe { self.sram.read_range((addr - SRAM_BASE) as usize, dst) };
        }
        if addr >= PSRAM_BASE && addr < PSRAM_BASE + PSRAM_SIZE as u64 {
            return unsafe { self.psram.read_range((addr - PSRAM_BASE) as usize, dst) };
        }
        if addr >= PSRAM_UNCACHED_BASE && addr < PSRAM_UNCACHED_BASE + PSRAM_SIZE as u64 {
            return unsafe { self.psram.read_range((addr - PSRAM_UNCACHED_BASE) as usize, dst) };
        }
        if addr >= FLASH_BASE && addr < FLASH_BASE + self.flash_ro.len() as u64 {
            let off = (addr - FLASH_BASE) as usize;
            if let Some(end) = off.checked_add(dst.len()) {
                if end <= self.flash_ro.len() {
                    dst.copy_from_slice(&self.flash_ro[off..end]);
                    return true;
                }
            }
            return false;
        }
        if let Some(ref nor) = self.nor {
            if addr >= NOR_XIP_BASE && addr < NOR_XIP_BASE + nor.len as u64 {
                return unsafe { nor.read_range((addr - NOR_XIP_BASE) as usize, dst) };
            }
        }
        false
    }

    #[inline]
    pub(super) fn mem_read_vec(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; len];
        self.mem_read(addr, &mut buf).then_some(buf)
    }

    #[inline]
    pub(super) fn mem_write(&self, addr: u64, src: &[u8]) -> bool {
        if src.is_empty() {
            return true;
        }
        if addr >= SRAM_BASE && addr < SRAM_BASE + SRAM_SIZE as u64 {
            return unsafe { self.sram.write_range((addr - SRAM_BASE) as usize, src) };
        }
        if addr >= PSRAM_BASE && addr < PSRAM_BASE + PSRAM_SIZE as u64 {
            return unsafe { self.psram.write_range((addr - PSRAM_BASE) as usize, src) };
        }
        if addr >= PSRAM_UNCACHED_BASE && addr < PSRAM_UNCACHED_BASE + PSRAM_SIZE as u64 {
            return unsafe { self.psram.write_range((addr - PSRAM_UNCACHED_BASE) as usize, src) };
        }
        if let Some(ref nor) = self.nor {
            if addr >= NOR_XIP_BASE && addr < NOR_XIP_BASE + nor.len as u64 {
                return unsafe { nor.write_range((addr - NOR_XIP_BASE) as usize, src) };
            }
        }
        false
    }

    #[inline]
    pub(super) fn nor_len(&self) -> usize {
        self.nor.as_ref().map(|n| n.len).unwrap_or(0)
    }

    #[inline]
    pub(super) fn nor_ptr(&self) -> *const u8 {
        self.nor
            .as_ref()
            .map(|n| n.as_mut_ptr() as *const u8)
            .unwrap_or(std::ptr::null())
    }
}
