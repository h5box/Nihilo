/* g431xb-ram.ld - an STM32G431xB whose program a debugger has put into the RAM: SRAM1, SRAM2 and the CCM RAM, 32 KiB in one
 * piece (RM table 3). It gives the core the stack, the first address and VTOR as the vectors say, which lie at the
 * beginning: `ram-program` in package.nhl. */
MEMORY {
    RAM (rwx) : ORIGIN = 0x20000000, LENGTH = 32K
}
/* Named, or the linker loads the header of its own file as well. */
PHDRS { program PT_LOAD; }
ENTRY(Reset_Handler)

SECTIONS {
    .text : {
        _vectors = .;
        KEEP(*(.vectors))
        *(.text .text.*)
        *(.ramcode .ramcode.*)
        *(.rodata .rodata.*)
        . = ALIGN(4);
    } > RAM :program

    /* Already where it belongs: what startup.c copies is nothing. */
    .data : {
        *(.data .data.*)
        . = ALIGN(4);
        _sdata = .;
        _edata = .;
        _sidata = .;
    } > RAM

    .bss (NOLOAD) : {
        . = ALIGN(4);
        _sbss = .;
        *(.bss .bss.* COMMON)
        . = ALIGN(4);
        _ebss = .;
    } > RAM

    .noinit (NOLOAD) : {
        *(.noinit .noinit.*)
        . = ALIGN(4);
        _enoinit = .;
    } > RAM

    _estack = ORIGIN(RAM) + LENGTH(RAM);
    ASSERT(_vectors % 512 == 0, "the vectors must begin at a multiple of 512 bytes")
    ASSERT(_estack - _enoinit >= 1024, "static data leaves less than 1 KiB of RAM for the stack")

    /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*) *(.eh_frame .comment .note.* .ARM.attributes) }
}
