/* rp2040-ram.ld - an RP2040 whose program the ROM has put into the RAM: DS 2.8.4.3 */
MEMORY {
    RAM (rwx) : ORIGIN = 0x20000000, LENGTH = 264K
}
ENTRY(rp2040_ram_start)

SECTIONS {
    .text : {
        KEEP(*(.ramstart))
        . = ALIGN(256); /* VTOR */
        _vectors = .;
        KEEP(*(.vectors))
        *(.text .text.*)
        *(.ramcode .ramcode.* .fastcode .fastcode.*)
        *(.rodata .rodata.*)
        . = ALIGN(4);
    } > RAM

    /* Already where it belongs: what cortex.c copies is nothing. */
    .data : {
        *(.data .data.* .fastdata .fastdata.*)
        . = ALIGN(4);
        _sdata = .;
        _edata = .;
        _sfast = .;
        _efast = .;
        _sidata = .;
        _sifast = .;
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

    _estack = (ORIGIN(RAM) + LENGTH(RAM)) & ~7;
    ASSERT(_estack - _enoinit >= 256, "static data leaves less than 256 bytes of RAM for the stack")

    /DISCARD/ : { *(.boot2) *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.* .eh_frame .comment .note.*) }
}
