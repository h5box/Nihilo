/* The same chip, whose last 8 KiB of RAM are for code and what it works with, at an address of their
 * own. Constants are read where the flash is seen a second time. */
ENTRY(_start)
/* Named, or the linker would load the headers of the file where there is room below the code. */
PHDRS { code PT_LOAD FLAGS(5); constants PT_LOAD FLAGS(4); data PT_LOAD FLAGS(6); fast PT_LOAD FLAGS(7); none PT_LOAD FLAGS(6); }
SECTIONS {
    .text : { KEEP(*(.init)) *(.text*) . = ALIGN(4); } > FLASH :code
    .rodata ADDR(.text) + SIZEOF(.text) - ORIGIN(FLASH) + ORIGIN(SEEN) : AT(LOADADDR(.text) + SIZEOF(.text)) {
        *(.rodata* .srodata*) . = ALIGN(4);
    } :constants
    .data : AT(LOADADDR(.rodata) + SIZEOF(.rodata)) { _data = .; *(.data* .sdata*) . = ALIGN(4); _edata = .; } > RAM :data
    .bss (NOLOAD) : AT(ADDR(.bss)) { _bss = .; *(.bss* .sbss* COMMON) . = ALIGN(4); _ebss = .; } > RAM :none
    .fast : AT(LOADADDR(.data) + SIZEOF(.data)) { _fast = .; *(.ramcode*) *(.fast*) . = ALIGN(4); _efast = .; } > FAST :fast
    /DISCARD/ : { *(.ARM.exidx* .ARM.extab*) }
    _data_kept = LOADADDR(.data);
    _fast_kept = LOADADDR(.fast);
    _stack = ORIGIN(RAM) + LENGTH(RAM) - 8K;
}
