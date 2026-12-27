/* cortex.ld - the sections of a program for a Cortex-M. The linker script of a chip is
 *
 *     MEMORY {
 *         FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 128K
 *         RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 22K
 *         FAST  (rwx) : ORIGIN = 0x20005800, LENGTH = 10K
 *     }
 *     INCLUDE cortex.ld
 *
 * and for a chip without fast memory REGION_ALIAS("FAST", RAM) after its MEMORY. */
ENTRY(Reset_Handler)

SECTIONS {
    .text : {
        _vectors = .;
        KEEP(*(.vectors))
        /* The files of the program are called program-000.o and so on. Behind the drivers come its constants, strings
         * last, then its code, and main() at the end: a line more in there leaves all others where they are, and what
         * they read. A new string moves only strings, as long as there is room for it below the next multiple of 128. */
        *(EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .text EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .text.*
          EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .rodata EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .rodata.*)
        *(.rodata .rodata.[!s]*)
        *(.rodata.*)
        . = ALIGN(128);
        *(.text .text.[!m]* .text.m[!a]* .text.ma[!i]* .text.mai[!n]* .text.main?*)
        *(.text.main)
        . = ALIGN(4);
    } > FLASH

    .fast : {
        . = ALIGN(4);
        _sfast = .;
        *(.fastcode .fastcode.*)
        *(.fastdata .fastdata.*)
        . = ALIGN(4);
        _efast = .;
    } > FAST AT > FLASH
    _sifast = LOADADDR(.fast);

    .data : {
        . = ALIGN(4);
        _sdata = .;
        *(.ramcode .ramcode.*)
        *(.data .data.*)
        . = ALIGN(4);
        _edata = .;
    } > RAM AT > FLASH
    _sidata = LOADADDR(.data);

    .bss (NOLOAD) : {
        . = ALIGN(4);
        _sbss = .;
        *(.bss .bss.* COMMON)
        . = ALIGN(4);
        _ebss = .;
    } > RAM

    /* Keeps what it holds over a reset. */
    .noinit (NOLOAD) : {
        *(.noinit .noinit.*)
        . = ALIGN(4);
        _enoinit = .;
    } > RAM

    _estack = (ORIGIN(RAM) + LENGTH(RAM)) & ~7;
    ASSERT(_vectors % 128 == 0, "the vectors must begin at a multiple of 128 bytes")
    ASSERT(_estack - _enoinit >= 256, "static data leaves less than 256 bytes of RAM for the stack")

    /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.* .eh_frame .comment .note.*) }
}
