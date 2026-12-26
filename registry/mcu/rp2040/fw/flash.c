/* flash.c - what the RP2040 does with the flash beside it, a W25Q16JV, apart from reading it (DS 2.8.3.1.3 and 4.10).
 *
 * Until all of that is over nothing can be read from the flash, where this program and the handlers of its interrupts
 * are. So what does it stands in the RAM, calls nothing but the ROM, and lets no interrupt come in between. */
#include "rp2.h"

#define SSI(offset) (0x18000000u + (offset))
#define SSI_CTRLR0 SSI(0x00)
#define SSI_SSIENR SSI(0x08)
#define SSI_BAUDR SSI(0x14)
#define SSI_SR SSI(0x28)
#define SSI_DR SSI(0x60)
#define SSI_SPI_CTRLR0 SSI(0xf4)
#define RECEIVED BIT(3) /* in SR */
/* IO_QSPI, DS 2.19.6.2: its OUTOVER holds the select line of the flash. */
#define SELECT_CTRL 0x4001800cu
#define HELD_LOW (2u << 8)
#define HELD_HIGH (3u << 8)

enum { ERASE, PROGRAM, TELL_NUMBER };

/* The number of the flash: a command, four bytes of nothing, and eight bytes. W25Q16JV 8.2.31 */
HAL_IN_RAM static uint64_t read_number(void) {
    uint64_t number = 0;
    io_put(SELECT_CTRL, HELD_LOW);
    for (uint32_t i = 0; i < 13; i++) {
        io_put(SSI_DR, i ? 0 : 0x4b);
        while (!(io_get(SSI_SR) & RECEIVED)) {
        }
        number = number << 8 | (io_get(SSI_DR) & 0xff);
    }
    io_put(SELECT_CTRL, HELD_HIGH);
    return number;
}

HAL_IN_RAM static uint64_t works(uint32_t what, uint32_t at, uint32_t from, const io_rom_function rom[4]) {
    /* How boot2.c has set the flash to be read */
    uint32_t control = io_get(SSI_CTRLR0), way = io_get(SSI_SPI_CTRLR0), baud = io_get(SSI_BAUDR);
    uint64_t number = 0;
    io_rom_call(rom[0], 0, 0, 0, 0);
    io_rom_call(rom[1], 0, 0, 0, 0);
    if (what == ERASE)
        io_rom_call(rom[2], at, 4096, 4096, 0x20);
    else if (what == PROGRAM)
        io_rom_call(rom[2], at, from, 256, 0);
    else
        number = read_number();
    io_rom_call(rom[3], 0, 0, 0, 0); /* which also lets go of the select line */
    io_put(SSI_SSIENR, 0);
    io_put(SSI_CTRLR0, control);
    io_put(SSI_SPI_CTRLR0, way);
    io_put(SSI_BAUDR, baud);
    io_put(SSI_SSIENR, 1);
    return number;
}

static uint64_t flash_works(uint32_t what, uint32_t at, uint32_t from) {
    /* connect_internal_flash, flash_exit_xip, flash_range_erase or flash_range_program, flash_flush_cache */
    const io_rom_function rom[] = {io_rom_find("IF"), io_rom_find("EX"), io_rom_find(what == ERASE ? "RE" : "RP"),
                                   io_rom_find("FC")};
    uint32_t old = io_irq_off();
    uint64_t number = works(what, at, from, rom);
    io_irq_restore(old);
    return number;
}

void flash_does(uint32_t at, const uint8_t *page) {
    flash_works(page ? PROGRAM : ERASE, at, page ? io_address(page) : 0);
}

uint64_t chip_number(void) {
    return flash_works(TELL_NUMBER, 0, 0);
}
