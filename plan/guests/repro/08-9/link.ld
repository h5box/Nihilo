/* Linker script for repro 08-9: IMAGE_DEF at 0x10000000, vector table at 0x10000200. */
MEMORY {
    FLASH (rx) : ORIGIN = 0x10000000, LENGTH = 64K
}
SECTIONS {
    .image_def 0x10000000 : { KEEP(*(.image_def)) } > FLASH
    .vectors   0x10000200 : { KEEP(*(.vectors)) } > FLASH
    .text                 : { *(.text*) *(.rodata*) } > FLASH
}
