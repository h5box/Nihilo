/* The made-up chip of these tests. */
MEMORY {
    FLASH (rx) : ORIGIN = 0x00010000, LENGTH = 64K
    RAM (rwx) : ORIGIN = 0x20000000, LENGTH = 32K
}
ENTRY(_start)
SECTIONS {
    .text : { KEEP(*(.init)) *(.text*) *(.rodata* .srodata*) . = ALIGN(4); } > FLASH
    .data : { _data = .; *(.data* .sdata*) *(.ramcode*) . = ALIGN(4); _edata = .; } > RAM AT > FLASH
    .bss : { _bss = .; *(.bss* .sbss* COMMON) . = ALIGN(4); _ebss = .; } > RAM
    _data_kept = LOADADDR(.data);
    _stack = ORIGIN(RAM) + LENGTH(RAM);
}
