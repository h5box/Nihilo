MEMORY {
    FLASH (rx)  : ORIGIN = DEFINED(FLASH_AT) ? FLASH_AT : 0, LENGTH = 256K
    RAM   (rwx) : ORIGIN = DEFINED(RAM_AT) ? RAM_AT : 0x20000000, LENGTH = 16K
}
SECTIONS {
    .text : { KEEP(*(.vectors)) *(.text* .rodata* .init .fini .glue* .vfp11* .v4_bx) } > FLASH
    .ARM.exidx : { __exidx_start = .; *(.ARM.exidx* .ARM.extab*) __exidx_end = .; } > FLASH
    .data : { _sdata = .; *(.data*) . = ALIGN(4); _edata = .; } > RAM AT > FLASH
    _sidata = LOADADDR(.data);
    .bss (NOLOAD) : { _sbss = .; *(.bss* COMMON) . = ALIGN(8); _ebss = .; _end = .; } > RAM
    _estack = ORIGIN(RAM) + LENGTH(RAM);
}
