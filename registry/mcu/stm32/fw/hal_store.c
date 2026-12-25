/* hal_store.c - see hal_store.h. RM is RM0440 Rev 8, its chapter 5 about the STM32G431; the first bank of
 * the STM32G474, chapter 3, works the same way, and so does the flash of the STM32G031, RM0444 chapter 3.
 *
 * Two pages take turns: a block goes to the one that does not hold the last. A page begins with a
 * double word that is programmed last and makes the block count: a checksum of all the rest, and a
 * number that grows with every block. */
#include "hal_mcu.h"
#ifdef HAL_HAS_STORE
#include "hal_store.h"
#include "stm32.h"

#define PAGE_BYTES 2048
/* Even: ^ 1 is the other one. */
#if defined STM32G474 || defined STM32G031
#define FIRST_PAGE 30u
#else
#define FIRST_PAGE 62u
#endif
#define ADDRESS_OF(page) (0x08000000u + PAGE_BYTES * (page))
_Static_assert(HAL_STORE_BYTES == PAGE_BYTES - 8, "a page holds a block and its head");

/* The second word of a page: number << 12 | length */
#define LENGTH(head) ((head) & 0xfffu)
#define NUMBER(head) ((head) >> 12)

/* FLASH_ACR */
#define DCEN BIT(10)
#define DCRST BIT(12)
/* FLASH_SR */
#define FLASH_ERRORS 0xc3fau
#ifdef STM32G031
#define FLASH_BSY (BIT(16) | BIT(18)) /* and CFGBSY */
#else
#define FLASH_BSY BIT(16)
#endif
/* FLASH_CR */
#define FLASH_PG BIT(0)
#define FLASH_PER BIT(1)
#define FLASH_STRT BIT(16)
#define FLASH_LOCK BIT(31)
/* FLASH_ECCR */
#define ECCD BIT(31)
#ifndef STM32G031
/* SYSF_ECC, BK_ECC and the address: a word of the first bank that the program can write has neither */
#define ECC_WHERE (BIT(22) | BIT(21) | 0x7ffffu)
static bool is_ours(uint32_t found) {
    return (found & ECC_WHERE) - PAGE_BYTES * FIRST_PAGE < 2 * PAGE_BYTES;
}
#else
/* SYSF_ECC and the address. RM0444 counts it in bytes in 3.3.3 and in double words in 3.7.6, so either has to do:
 * a device that starts anew for ever because of its settings would be worse. */
#define ECC_WHERE (BIT(20) | 0xffffu)
static bool is_ours(uint32_t found) {
    uint32_t at = found & ECC_WHERE;
    return at - PAGE_BYTES * FIRST_PAGE < 2 * PAGE_BYTES || at - PAGE_BYTES * FIRST_PAGE / 8 < 2 * PAGE_BYTES / 8;
}
#endif

/* RM 5.3.2: two wrong bits in a double word raise an NMI when it is read. What a write leaves that has
 * lost its supply can be such a word; the checksum tells that the block is none. In the program such a word
 * is no instruction to go on with, and a crystal that has stopped raises an NMI, too: the device starts anew then. */
void NMI_Handler(void);
void NMI_Handler(void) {
    uint32_t found = io_get(FLASH_ECCR);
    if ((found & ECCD) && is_ours(found)) {
        io_put(FLASH_ECCR, ECCD);
        io_barrier(); /* else the core could find the NMI still there and come again */
        return;
    }
    /* A fault in here would lock the core up. */
    io_barrier();
    io_put(SCB_AIRCR, SYSRESETREQ);
    for (;;)
        io_sleep();
}

/* CRC-32 of IEEE 802.3 over one more word */
static uint32_t crc_of(uint32_t crc, uint32_t word) {
    crc ^= word;
    for (int i = 0; i < 32; i++)
        crc = crc >> 1 ^ (crc & 1 ? 0xedb88320u : 0);
    return crc;
}

/* The head of a page, or 0 if it holds no block. */
static uint32_t head_of(uint32_t page) {
    uint32_t from = ADDRESS_OF(page), head = io_get(from + 4), length = LENGTH(head);
    if (length > HAL_STORE_BYTES)
        return 0;
    uint32_t crc = crc_of(~0u, head);
    for (uint32_t i = 0; i < length; i += 4)
        crc = crc_of(crc, io_get(from + 8 + i));
    return io_get(from) == ~crc && NUMBER(head) ? head : 0;
}

/* The page with the last block and its head, which is 0 if there is none. */
static uint32_t last_page(uint32_t *head) {
    uint32_t first = head_of(FIRST_PAGE), second = head_of(FIRST_PAGE + 1);
    bool later = NUMBER(second) > NUMBER(first);
    *head = later ? second : first;
    return FIRST_PAGE + later;
}

int hal_store_read(void *to, size_t n) {
    uint32_t head, from = ADDRESS_OF(last_page(&head)) + 8, word = 0;
    if (!head || LENGTH(head) != n)
        return HAL_EDATA;
    uint8_t *bytes = to;
    for (uint32_t i = 0; i < n; i++) {
        if (i % 4 == 0)
            word = io_get(from + i);
        bytes[i] = (uint8_t)(word >> 8 * (i % 4));
    }
    return 0;
}

static void flash_ready(void) {
    while (io_get(FLASH_SR) & FLASH_BSY) {
    }
}

/* RM 5.3.6 */
#ifdef STM32G031
static void erase(uint32_t page) {
    io_set(FLASH_CR, FLASH_PER | page << 3);
    without_flash(FLASH_CR, FLASH_STRT, FLASH_SR, FLASH_BSY);
    io_clear(FLASH_CR, FLASH_PER | 63u << 3);
}
#else
static void erase(uint32_t page) {
    io_put(FLASH_CR, FLASH_PER | page << 3 | io_get(FLASH_CR));
    io_set(FLASH_CR, FLASH_STRT);
    flash_ready();
    io_clear(FLASH_CR, FLASH_PER | 63u << 3);
    /* RM 5.3.7: the cache still has what was there. It can only be emptied while it is off. */
    io_clear(FLASH_ACR, DCEN);
    io_set(FLASH_ACR, DCRST);
    io_clear(FLASH_ACR, DCRST);
    io_set(FLASH_ACR, DCEN);
}
#endif

/* RM 5.3.7. A double word that is not blank stays as it is, which the checksum finds. */
static void program(uint32_t at, uint32_t low, uint32_t high) {
    io_put(at, low);
    io_put(at + 4, high);
    io_barrier();
    flash_ready();
}

/* Four bytes of the block, and zeros behind its end */
static uint32_t word_at(const uint8_t *from, size_t n, uint32_t i) {
    uint32_t word = 0;
    for (uint32_t k = 0; k < 4 && i + k < n; k++)
        word |= (uint32_t)from[i + k] << 8 * k;
    return word;
}

int hal_store_write(const void *from, size_t n) {
    if (n > HAL_STORE_BYTES)
        return HAL_ERANGE;
    uint32_t head, page = last_page(&head) ^ 1, at = ADDRESS_OF(page);
    head = (NUMBER(head) + 1) << 12 | (uint32_t)n;
    io_put(FLASH_SR, FLASH_ERRORS); /* with one of them set nothing is programmed */
    if (io_get(FLASH_CR) & FLASH_LOCK) {
        io_put(FLASH_KEYR, 0x45670123); /* RM 5.7.3 */
        io_put(FLASH_KEYR, 0xcdef89ab);
    }
    /* Always, for a page can look blank whose erasing has lost its supply. */
#ifdef STM32G031
    erase(page);
#else
    stand_still(erase, page);
#endif
    io_set(FLASH_CR, FLASH_PG);
    uint32_t crc = crc_of(~0u, head);
    for (uint32_t i = 0; i < n; i += 8) {
        uint32_t low = word_at(from, n, i), high = word_at(from, n, i + 4);
        crc = crc_of(crc, low);
        if (i + 4 < n)
            crc = crc_of(crc, high);
        program(at + 8 + i, low, high);
    }
    program(at, ~crc, head);
    io_clear(FLASH_CR, FLASH_PG);
    io_set(FLASH_CR, FLASH_LOCK);
    return head_of(page) == head ? 0 : HAL_EDATA;
}

#endif
