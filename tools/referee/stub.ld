SECTIONS { .img 0x0 : { *(.img) } .st 0x20000000 : { *(.ram) } . = 0x40000000; .text : { *(.text*) *(.rodata*) *(.data*) *(.bss*) } }
