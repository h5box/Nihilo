/* f103x8-ram.ld - an STM32F103x8 whose program the boot loader of the chip has put into the RAM. The first 512 bytes are the
 * boot loader's own: it refuses to write there (AN2606 table 46, and table 47 for V2.2). Its command Go finds the stack
 * and the first address where the program lies (AN3155 3.5). */
MEMORY {
    RAM (rwx) : ORIGIN = 0x20000200, LENGTH = 20K - 512
}
/* Named, or the linker puts the header of its own file into the free 512 bytes. */
PHDRS { program PT_LOAD; }
ENTRY(Reset_Handler)

SECTIONS {
    .text : {
        _vectors = .;
        KEEP(*(.vectors))
        *(.text .text.*)
        *(.ramcode .ramcode.* .fastcode .fastcode.*)
        *(.rodata .rodata.*)
        . = ALIGN(4);
    } > RAM :program

    /* Already where it belongs: what startup.c copies is nothing. */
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
    ASSERT(_vectors % 256 == 0, "the vectors must begin at a multiple of 256 bytes")
    ASSERT(_estack - _enoinit >= 256, "static data leaves less than 256 bytes of RAM for the stack")

    /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.* .eh_frame .comment .note.*) }
}
