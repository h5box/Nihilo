/* What all STM32 have in common */
ENTRY(Reset_Handler)

SECTIONS {
    /* Only with package `firmware/bus-loader`: it takes four pages, and the program behind it begins with what the
     * loader knows it by. Its variables lie where the program has its stack, and above them stands what the
     * two tell each other. */
    .loader : {
        *(.loader.vectors)
        KEEP(*(.loader.setup))
        *(.loader.text .loader.rodata .loader.rodata.*)
        . = ALIGN(8K); /* nothing stays nothing */
    } > FLASH
    .sealed : {
        KEEP(*(.sealed))
        . = ALIGN(512);
    } > FLASH

    .text : {
        KEEP(*(.vectors))
        /* The constants of a file stand behind its code, and the program is the last file: a change in it leaves the
         * drivers where they were. Strings are joined into one section, and that moves. */
        *(.text .text.* .rodata .rodata.[!s]*)
        *(.rodata.*)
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

    /* What a reset leaves as it is, unless the supply went too */
    .noinit (NOLOAD) : {
        *(.noinit .noinit.*)
        . = ALIGN(4);
        _enoinit = .;
    } > RAM

    _estack = ORIGIN(RAM) + LENGTH(RAM) - (SIZEOF(.loader) > 0 ? 16 : 0);
    ASSERT(_estack - _enoinit >= 1024, "static data leaves less than 1 KiB of RAM for the stack")

    .stack.loader ORIGIN(RAM) + LENGTH(RAM) - 4K (NOLOAD) : {
        _loader_bss = .;
        *(.loader.bss)
        . = ALIGN(4);
        _loader_ebss = .;
    }
    .loader.data : { *(.loader.data) }
    ASSERT(SIZEOF(.loader.data) == 0, "nobody gives variables of the loader their first values")
    _loader_stack = ORIGIN(RAM) + LENGTH(RAM) - 16;
    ASSERT(_loader_stack - _loader_ebss >= 1024, "the variables of the loader leave no room for its stack")
    ASSERT(SIZEOF(.loader) <= 8K, "the loader for the bus has 8 KiB of flash")
    ASSERT(SIZEOF(.loader) == 0 || LOADADDR(.data) + SIZEOF(.data) <= ORIGIN(FLASH) + 66K,
           "with the loader for the bus a program has 58 KiB of flash")

    /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab .ARM.extab.*) *(.eh_frame .comment .note.* .ARM.attributes) }
}
