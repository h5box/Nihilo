/* The last sector is for settings. ST's start-up code names the rest. */
ENTRY(Reset_Handler)
_estack = 0x20020000;
MEMORY {
    FLASH (rx) : ORIGIN = 0x08000000, LENGTH = 896K
    RAM (rw) : ORIGIN = 0x20000000, LENGTH = 128K
}
SECTIONS {
    .isr_vector : { KEEP(*(.isr_vector)) } >FLASH
    .text : { *(.text*) *(.rodata*) } >FLASH
    .ARM.exidx : { *(.ARM.exidx*) } >FLASH
    _sidata = LOADADDR(.data);
    .data : { _sdata = .; *(.data*) . = ALIGN(4); _edata = .; } >RAM AT>FLASH
    .bss : { _sbss = .; *(.bss*) *(COMMON) . = ALIGN(4); _ebss = .; } >RAM
}
