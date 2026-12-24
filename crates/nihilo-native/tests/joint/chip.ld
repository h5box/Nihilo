/* The board mps2-an386 of QEMU: code from 0 on, data in its first RAM. */
ENTRY(reset)
SECTIONS {
    . = 0; .text : { KEEP(*(.vectors)) *(.text*) *(.rodata*) }
    .ARM.exidx : { *(.ARM.exidx*) }
    . = 0x20000000; .data : { *(.data*) } .bss : { *(.bss*) *(COMMON) }
    stack_top = 0x20010000;
}
