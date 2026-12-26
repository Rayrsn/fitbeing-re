/* Actions ATS3085S (Zeblaze Btalk 3 GPS) memory map — fw0_sys XIP slot */
MEMORY
{
  /* First 0x200 bytes hold Actions firmware header; Cortex-M4F VTOR starts at 0x1000_0200 */
  HDR   (R)   : ORIGIN = 0x10000000, LENGTH = 0x00000200
  FLASH (RX)  : ORIGIN = 0x10000200, LENGTH = 0x0020FE00
  SRAM  (RWX) : ORIGIN = 0x2ff00000, LENGTH = 0x00100000
  PSRAM (RW)  : ORIGIN = 0x38000000, LENGTH = 0x00800000
}

ENTRY(Reset_Handler)

SECTIONS
{
  .header ORIGIN(HDR) :
  {
    KEEP(*(.header));
  } > HDR

  .vector_table ORIGIN(FLASH) :
  {
    KEEP(*(.vector_table.reset_vector));
    KEEP(*(.vector_table.exceptions));
    KEEP(*(.vector_table.irqs));
  } > FLASH

  .text : ALIGN(4)
  {
    *(.text .text.*);
    *(.rodata .rodata.*);
  } > FLASH

  .bss (NOLOAD) : ALIGN(4)
  {
    _sbss = .;
    *(.bss .bss.*);
    *(COMMON);
    _ebss = .;
  } > SRAM

  _stack_top = ORIGIN(SRAM) + LENGTH(SRAM);
}
