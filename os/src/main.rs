#![no_std]
#![no_main]

mod hal;

use core::panic::PanicInfo;
use hal::{rgb565, sdma2_copy, FB_HEIGHT, FB_WIDTH, PSRAM_FB_ADDR, SRAM_SCRATCH_ROW};

extern "C" {
    static _stack_top: u8;
}

#[link_section = ".vector_table.reset_vector"]
#[no_mangle]
pub static __RESET_VECTOR: [unsafe extern "C" fn(); 2] = [
    // Initial SP occupies word 0 via linker symbol cast.
    unsafe { core::mem::transmute(&_stack_top as *const u8) },
    Reset_Handler,
];

#[link_section = ".vector_table.exceptions"]
#[no_mangle]
pub static __EXCEPTIONS: [unsafe extern "C" fn(); 14] = [
    Default_Handler, // NMI
    Default_Handler, // HardFault
    Default_Handler, // MemManage
    Default_Handler, // BusFault
    Default_Handler, // UsageFault
    Default_Handler, Default_Handler, Default_Handler, Default_Handler,
    Default_Handler, // SVCall
    Default_Handler, // DebugMon
    Default_Handler,
    Default_Handler, // PendSV
    Default_Handler, // SysTick
];

#[no_mangle]
pub unsafe extern "C" fn Reset_Handler() {
    // Draw a solid teal-green bar onto the 466x466 AMOLED framebuffer via real SDMA2.
    let row = SRAM_SCRATCH_ROW as *mut u16;
    let color = rgb565(0x10, 0xd8, 0x90);
    for x in 0..FB_WIDTH {
        row.add(x).write_volatile(color);
    }
    let row_bytes = (FB_WIDTH * 2) as u32;
    for y in 0..FB_HEIGHT {
        sdma2_copy(SRAM_SCRATCH_ROW as u32, (PSRAM_FB_ADDR + y * FB_WIDTH * 2) as u32, row_bytes);
    }
    loop {
        core::arch::asm!("wfi");
    }
}

#[no_mangle]
pub unsafe extern "C" fn Default_Handler() {
    loop {
        core::arch::asm!("wfi");
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {
        unsafe { core::arch::asm!("wfi") };
    }
}
