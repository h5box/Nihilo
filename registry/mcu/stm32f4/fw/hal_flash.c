/* hal_flash.c - the flash of the STM32F405, see stm32_flash.h. RM is RM0090 Rev 23, its chapter 3. */
#include <stm32.h>
#include <stm32_flash.h>

enum { FIRST_SECTOR = 10 };

/* FLASH_ACR */
#define DCEN BIT(10)
#define DCRST BIT(12)
/* FLASH_SR */
#define FLASH_ERRORS 0xf2u
#define FLASH_BSY BIT(16)
/* FLASH_CR: 32 bits at a time, for 2.7 V and more */
#define FLASH_PG BIT(0)
#define FLASH_SER BIT(1)
#define FLASH_X32 (2u << 8)
#define FLASH_STRT BIT(16)
#define FLASH_LOCK BIT(31)

void flash_opens(void) {
    io_put(FLASH_SR, FLASH_ERRORS);
    if (io_get(FLASH_CR) & FLASH_LOCK) {
        io_put(FLASH_KEYR, 0x45670123); /* RM 3.6.1 */
        io_put(FLASH_KEYR, 0xcdef89ab);
    }
}

void flash_closes(void) {
    io_put(FLASH_CR, FLASH_LOCK);
}

void flash_programs(void) {
    io_put(FLASH_CR, FLASH_X32 | FLASH_PG);
}

static void flash_ready(void) {
    while (io_get(FLASH_SR) & FLASH_BSY) {
    }
}

/* RM 3.6.3 */
void flash_erases(uint32_t at) {
    uint32_t sector = FIRST_SECTOR + (at - STORE_BEGINS) / SECTOR_BYTES;
    io_put(FLASH_CR, FLASH_X32 | FLASH_SER | sector << 3);
    io_put(FLASH_CR, FLASH_X32 | FLASH_SER | sector << 3 | FLASH_STRT);
    flash_ready();
    io_put(FLASH_CR, FLASH_X32);
    /* RM 3.6.4: the cache still has what was there. It can only be emptied while it is off. */
    io_clear(FLASH_ACR, DCEN);
    io_set(FLASH_ACR, DCRST);
    io_clear(FLASH_ACR, DCRST);
    io_set(FLASH_ACR, DCEN);
}

/* RM 3.6.4 */
void flash_word(uint32_t at, uint32_t word) {
    io_put(at, word);
    io_barrier();
    flash_ready();
}
