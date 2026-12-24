/* The made-up chip of these tests. Its memories stand in front of this. */
ENTRY(_start)
SECTIONS {
    .text : { KEEP(*(.init)) *(.text*) *(.rodata* .srodata*) . = ALIGN(4); } > FLASH
    .data : { _data = .; *(.data* .sdata*) *(.ramcode*) *(.fast*) . = ALIGN(4); _edata = .; } > RAM AT > FLASH
    .bss : { _bss = .; *(.bss* .sbss* COMMON) . = ALIGN(4); _ebss = .; } > RAM
    /DISCARD/ : { *(.ARM.exidx* .ARM.extab*) }
    _data_kept = LOADADDR(.data);
    _fast = 0; _efast = 0; _fast_kept = 0;
    _stack = ORIGIN(RAM) + LENGTH(RAM);
}
