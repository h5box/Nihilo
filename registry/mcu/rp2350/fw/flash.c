/* flash.c - what the ROM of the RP2350 does with the flash inside, and what it knows of the chip (DS 5.4.8). */
#include "rp2.h"

/* DS 12.14.6: how QMI reads the flash */
#define QMI_M0_TIMING 0x400d000cu
#define QMI_M0_RCMD 0x400d0014u

void flash_does(uint32_t at, const uint8_t *page) {
    /* DS 5.4.8.7: the ways to read that the ROM can set up, by their commands */
    uint32_t command = io_get(QMI_M0_RCMD) & 0xff, divider = io_get(QMI_M0_TIMING) & 0xff;
    uint32_t mode = command == 0xeb ? 3 : command == 0xbb ? 2 : command == 0x0b ? 1 : 0;
    uint32_t old = io_irq_off();
    io_rom("IF", 0, 0, 0, 0); /* connect_internal_flash */
    io_rom("EX", 0, 0, 0, 0); /* flash_exit_xip */
    if (page)
        io_rom("RP", at, io_address(page), 256, 0); /* flash_range_program */
    else
        io_rom("RE", at, 4096, 4096, 0x20); /* flash_range_erase */
    io_rom("FC", 0, 0, 0, 0);               /* flash_flush_cache */
    io_rom("XM", mode, divider, 0, 0);      /* flash_select_xip_read_mode */
    io_irq_restore(old);
}

uint64_t chip_number(void) {
    enum { CHIP_INFO = 1, WORDS = 4 };
    uint32_t info[WORDS];
    return io_sys_info(info, WORDS, CHIP_INFO) == WORDS ? (uint64_t)info[3] << 32 | info[2] : 0;
}
