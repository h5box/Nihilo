/* ESP32-C3 started by direct boot (TRM 7.2): the ROM maps the first 4 MiB of the flash twice, for
 * instructions to 0x42000000 and for data to 0x3c000000, and jumps to offset 8. Through the first
 * window only whole words can be read (TRM 3.3.1), so constants are linked for the second one. They fill the same
 * flash, as does what is copied into the RAM: `AT > FLASH` has all of it counted, and none of it reaches the settings. */
ENTRY(_start)

MEMORY {
    FLASH (rx)  : ORIGIN = 0x42000000, LENGTH = 4M - 8K /* the rest is for store.c */
    RAM   (rwx) : ORIGIN = 0x3fc80000, LENGTH = 384K
}

/* Named, or the linker would put the headers of the file into a segment of their own. */
PHDRS {
    code PT_LOAD FLAGS(5);
    constants PT_LOAD FLAGS(4);
    copied PT_LOAD FLAGS(5);
    data PT_LOAD FLAGS(6);
}

SECTIONS {
    .text : {
        KEEP(*(.magic))
        KEEP(*(.init))
        /* The files of the program are called program-000.o and so on: its code behind the drivers, and main() at the
         * end. The constants begin at a multiple of 4 KiB, which is more than they may ask for: they stay where they are
         * while main() grows by less, and so does whatever reads them. */
        *(EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .text EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .text.*)
        *(.text .text.[!m]* .text.m[!a]* .text.ma[!i]* .text.mai[!n]* .text.main?*)
        *(.text.main)
        . = ALIGN(4K);
    } > FLASH :code

    .rodata ADDR(.text) + SIZEOF(.text) - 0x42000000 + 0x3c000000 : {
        *(.rodata .rodata.[!s]* .srodata .srodata.*)
        *(.rodata.*) /* strings: one more moves no others */
        . = ALIGN(16);
    } AT > FLASH :constants

    /* The drivers, see irq.h: at the start of the RAM as the instruction bus sees it (TRM 3.3.2), which has the
     * alignment that mtvec needs */
    .ramcode 0x40380000 : {
        KEEP(*(.vectors))
        *(.flashmode)
        . = ALIGN(4);
        _eflashmode = .;
        /* What the program has in RAM begins at a whole word, whatever the length of the drivers: a loop at half a word
         * takes other times, and a function may be there for its time. */
        *(EXCLUDE_FILE(*program-[0-9][0-9][0-9].o) .ramcode)
        . = ALIGN(4);
        *(.ramcode)
        *(.text.memcpy .text.memmove .text.memset .text.memcmp .text.__*)
        . = ALIGN(16);
    } AT > FLASH :copied
    _siramcode = LOADADDR(.ramcode) - 0x42000000 + 0x3c000000;
    _sramcode = ORIGIN(RAM);
    _eramcode = ORIGIN(RAM) + SIZEOF(.ramcode);
    _sfirst = ORIGIN(RAM) + _eflashmode - ADDR(.ramcode); /* what follows is copied faster */

    .data _eramcode : {
        _sdata = .;
        *(.data .data.* .sdata .sdata.*)
        *(.ramdata)
        . = ALIGN(4);
        _edata = .;
    } > RAM AT > FLASH :data
    _sidata = LOADADDR(.data) - 0x42000000 + 0x3c000000;

    .bss (NOLOAD) : {
        _sbss = .;
        *(.bss .bss.* .sbss .sbss.* COMMON)
        . = ALIGN(4);
        _ebss = .;
    } > RAM :data

    /* What a reset leaves as it is, unless the supply went too */
    .noinit (NOLOAD) : {
        *(.noinit .noinit.*)
        . = ALIGN(4);
        _enoinit = .;
    } > RAM :data
    /* From here on the ROM uses the RAM in every start: buffers of the download mode, its stack, its variables
     * (bootloader.ld of ESP-IDF 5.3). One chip of revision 0.4 that started from flash left all below 0x3fcde400 as
     * it was; the download mode was not tried. */
    ASSERT(SIZEOF(.noinit) == 0 || _enoinit <= 0x3fccae00, "what a reset shall leave as it is lies where the ROM writes")

    /* The end is left to the ROM, whose functions a program may call: they have their variables from here on
     * (esp32c3.rom.ld of ESP-IDF). The first word of a stack from the end of the RAM is a pointer through which the ROM
     * calls its own delay, and a real chip hung in ets_printf() for that. It costs 6 of 384 KiB. */
    _estack = 0x3fcde710;
    ASSERT(_estack - _enoinit >= 4096, "static data leaves less than 4 KiB of RAM for the stack")

    /DISCARD/ : { *(.eh_frame .comment .note.*) }
}
