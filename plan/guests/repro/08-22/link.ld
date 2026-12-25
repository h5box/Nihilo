ENTRY(_start)
SECTIONS {
    . = 0x42000000;
    .text : {
        KEEP(*(.text.entry))
        . = ALIGN(256);
        KEEP(*(.text.vectors))
        *(.text*)
    }
}
