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
        /* The constants of a file stand behind its code, and the program is the last file: a change in it leaves the
         * drivers where they were. Strings are joined into one section, and that moves. */
        *(.text .text.* .rodata .rodata.[!s]*)
        *(.rodata.*)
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
