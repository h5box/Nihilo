/* STM32F405xG: 1 MiB of flash, of which hal_store.h has the last two sectors, 256 KiB; SRAM1 and SRAM2, 128 KiB in one piece (RM0090 2.3.1). The 64 KiB of CCM
 * RAM behind them hold no code and DMA does not reach them; variables go there that say so:
 * __attribute__((section(".ccm"))). They start with any value. */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 768K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 128K
    CCM   (rw)  : ORIGIN = 0x10000000, LENGTH = 64K
}
ENTRY(Reset_Handler)

SECTIONS {
    .text : {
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

    .data : {
        _sdata = .;
        *(.ramcode .ramcode.*)
        *(.data .data.*)
        . = ALIGN(4);
        _edata = .;
    } > RAM AT > FLASH
    _sidata = LOADADDR(.data);

    .bss (NOLOAD) : {
        _sbss = .;
        *(.bss .bss.* COMMON)
        . = ALIGN(4);
        _ebss = .;
    } > RAM

    .ccm (NOLOAD) : { *(.ccm .ccm.*) } > CCM

    _estack = ORIGIN(RAM) + LENGTH(RAM);
    ASSERT(_estack - _ebss >= 1024, "static data leaves less than 1 KiB of RAM for the stack")

    /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*) *(.eh_frame .comment .note.* .ARM.attributes) }
}
