/* hal_flash.c - the flash of an AT32M41x, see stm32_flash.h. RM is the reference manual, V2.02, its chapter 5. HICK,
 * without which it does not work (RM 5.2), stays on. */
#include <stm32.h>
#include <stm32_flash.h>

/* FLASH_STS */
#define OBF BIT(0)
#define FLASH_ENDS (BIT(2) | BIT(4) | BIT(5)) /* PRGMERR, EPPERR and ODF */
/* FLASH_CTRL */
#define FPRGM BIT(0)
#define SECERS BIT(1)
#define ERSTR BIT(6)
#define OPLK BIT(7)

static void flash_ready(void) {
    while (io_get(FLASH_STS) & OBF) {
    }
}

void flash_opens(void) {
    io_put(FLASH_STS, FLASH_ENDS);
    if (io_get(FLASH_CTRL) & OPLK) {
        io_put(FLASH_UNLOCK, 0x45670123); /* RM 5.2.1 */
        io_put(FLASH_UNLOCK, 0xcdef89ab);
    }
}

void flash_closes(void) {
    io_put(FLASH_CTRL, OPLK);
}

/* RM 5.2.2 */
void flash_erases(uint32_t at) {
    for (uint32_t sector = at; sector < at + SECTOR_BYTES; sector += 1024) {
        io_put(FLASH_CTRL, SECERS);
        io_put(FLASH_ADDR, sector);
        io_put(FLASH_CTRL, SECERS | ERSTR);
        flash_ready();
    }
}

void flash_programs(void) {
    io_put(FLASH_CTRL, FPRGM);
}

/* RM 5.2.3. A word that is not blank stays as it is, which the checksum finds. */
void flash_word(uint32_t at, uint32_t word) {
    io_put(at, word);
    io_barrier();
    flash_ready();
}
