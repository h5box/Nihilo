/* CH32V003: the program starts at 0, where the flash also appears. */
ENTRY(_start)

MEMORY {
    FLASH (rx)  : ORIGIN = 0x00000000, LENGTH = 16K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 2K
}

SECTIONS {
    .text : {
        KEEP(*(.init))
        . = 4; /* vector 1 */
        KEEP(*(.vectors))
        /* The files of the program are called program-000.o and so on. Behind the drivers come its constants, then its
         * code, and main() at the end: a line more in there leaves all others where they are, and what they read. */
        *(EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .text EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .text.*
          EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .rodata EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .rodata.*
          EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .srodata EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .srodata.*)
        *(.rodata .rodata.* .srodata .srodata.*)
        *(.text .text.[!m]* .text.m[!a]* .text.ma[!i]* .text.mai[!n]* .text.main?*)
        *(.text.main)
        . = ALIGN(4);
    } > FLASH

    .data : {
        _sdata = .;
        *(.ramcode)
        *(.data .data.* .sdata .sdata.*)
        . = ALIGN(4);
        _edata = .;
    } > RAM AT > FLASH
    _sidata = LOADADDR(.data);

    .bss (NOLOAD) : {
        _sbss = .;
        *(.bss .bss.* .sbss .sbss.* COMMON)
        . = ALIGN(4);
        _ebss = .;
    } > RAM

    /* What a reset leaves as it is, unless the supply went too */
    .noinit (NOLOAD) : {
        *(.noinit .noinit.*)
        . = ALIGN(4);
        _enoinit = .;
    } > RAM

    _estack = ORIGIN(RAM) + LENGTH(RAM);
    ASSERT(_estack - _enoinit >= 256, "static data leaves less than 256 bytes of RAM for the stack")

    /DISCARD/ : { *(.eh_frame .comment .note.*) }
}
