/* ESP32-C3 started by direct boot (TRM 7.2): the ROM maps the first 4 MiB of the flash twice, for
 * instructions to 0x42000000 and for data to 0x3c000000, and jumps to offset 8. Through the first
 * window only whole words can be read (TRM 3.3.1), so constants are linked for the second one. */
ENTRY(_start)

MEMORY {
    FLASH (rx)  : ORIGIN = 0x42000000, LENGTH = 4M
    RAM   (rwx) : ORIGIN = 0x3fc80000, LENGTH = 384K
}

/* Named, or the linker would put the headers of the file into a segment of their own. */
PHDRS {
    code PT_LOAD FLAGS(5);
    constants PT_LOAD FLAGS(4);
    data PT_LOAD FLAGS(6);
}

SECTIONS {
    .text : {
        KEEP(*(.magic))
        KEEP(*(.init))
        . = ALIGN(256); /* what mtvec needs */
        KEEP(*(.vectors))
        *(.text .text.*)
        . = ALIGN(16);
    } > FLASH :code

    .rodata ADDR(.text) + SIZEOF(.text) - 0x42000000 + 0x3c000000 : AT(LOADADDR(.text) + SIZEOF(.text)) {
        *(.rodata .rodata.* .srodata .srodata.*)
        . = ALIGN(16);
    } :constants

    .data : AT(LOADADDR(.rodata) + SIZEOF(.rodata)) {
        _sdata = .;
        *(.data .data.* .sdata .sdata.*)
        . = ALIGN(4);
        _edata = .;
    } > RAM :data
    _sidata = LOADADDR(.data) - 0x42000000 + 0x3c000000;

    .bss (NOLOAD) : {
        _sbss = .;
        *(.bss .bss.* .sbss .sbss.* COMMON)
        . = ALIGN(4);
        _ebss = .;
    } > RAM :data

    _estack = ORIGIN(RAM) + LENGTH(RAM);
    ASSERT(_estack - _ebss >= 4096, "static data leaves less than 4 KiB of RAM for the stack")

    /DISCARD/ : { *(.eh_frame .comment .note.*) }
}
