/* hal_store.c - see hal_store.h. RM is RM0090 Rev 23, its chapter 3.
 *
 * To erase the smallest sector that a program does not lie around takes a second or two. So a sector has places
 * for several blocks, which are filled one after the other, and two sectors take turns: the one that is
 * erased never holds the last block. A place begins with two words that are programmed last and make the
 * block count: a number that grows with every block, and a checksum of all the rest. */
#include "hal_store.h"
#include "stm32.h"

#define PLACE_BYTES 2048
enum { FIRST_SECTOR = 10, PLACES_OF_SECTOR = 4, PLACES = 2 * PLACES_OF_SECTOR };
#define SECTOR_BYTES 0x20000u
static uint32_t address_of(uint32_t place) {
    return 0x080c0000u + place / PLACES_OF_SECTOR * SECTOR_BYTES + place % PLACES_OF_SECTOR * PLACE_BYTES;
}
_Static_assert(HAL_STORE_BYTES == PLACE_BYTES - 8, "a place holds a block and its head");

/* The second word of a place: number << 12 | length */
#define LENGTH(head) ((head) & 0xfffu)
#define NUMBER(head) ((head) >> 12)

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

/* CRC-32 of IEEE 802.3 over one more word */
static uint32_t crc_of(uint32_t crc, uint32_t word) {
    crc ^= word;
    for (int i = 0; i < 32; i++)
        crc = crc >> 1 ^ (crc & 1 ? 0xedb88320u : 0);
    return crc;
}

/* The head of a place, or 0 if it holds no block. */
static uint32_t head_of(uint32_t place) {
    uint32_t from = address_of(place), head = io_get(from + 4), length = LENGTH(head);
    if (length > HAL_STORE_BYTES)
        return 0;
    uint32_t crc = crc_of(~0u, head);
    for (uint32_t i = 0; i < length; i += 4)
        crc = crc_of(crc, io_get(from + 8 + i));
    return io_get(from) == ~crc && NUMBER(head) ? head : 0;
}

/* The place with the last block and its head, which is 0 if there is none. */
static uint32_t last_place(uint32_t *head) {
    uint32_t last = PLACES - 1;
    *head = 0;
    for (uint32_t place = 0; place < PLACES; place++) {
        uint32_t found = head_of(place);
        if (NUMBER(found) > NUMBER(*head)) {
            *head = found;
            last = place;
        }
    }
    return last;
}

int hal_store_read(void *to, size_t n) {
    uint32_t head, from = address_of(last_place(&head)) + 8, word = 0;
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

/* RM 3.6.3 */
static void erase(uint32_t sector) {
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

static bool blank(uint32_t place) {
    uint32_t from = address_of(place);
    for (uint32_t i = 0; i < PLACE_BYTES; i += 4)
        if (io_get(from + i) != ~0u)
            return false;
    return true;
}

/* The next place of the same sector that nothing was written to, not even by a write that has lost its supply; or
 * the first of the other one. That is always erased, for it can look blank after an erasing cut short. */
static uint32_t next_place(uint32_t last) {
    uint32_t place = last + 1;
    while (place % PLACES_OF_SECTOR && !blank(place))
        place++;
    return place % PLACES;
}

/* RM 3.6.4 */
static void program(uint32_t at, uint32_t word) {
    io_put(at, word);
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
    uint32_t head, place = next_place(last_place(&head)), at = address_of(place);
    head = (NUMBER(head) + 1) << 12 | (uint32_t)n;
    io_put(FLASH_SR, FLASH_ERRORS);
    if (io_get(FLASH_CR) & FLASH_LOCK) {
        io_put(FLASH_KEYR, 0x45670123); /* RM 3.6.1 */
        io_put(FLASH_KEYR, 0xcdef89ab);
    }
    if (place % PLACES_OF_SECTOR == 0)
        stand_still(erase, FIRST_SECTOR + place / PLACES_OF_SECTOR);
    io_put(FLASH_CR, FLASH_X32 | FLASH_PG);
    uint32_t crc = crc_of(~0u, head);
    for (uint32_t i = 0; i < n; i += 4) {
        uint32_t word = word_at(from, n, i);
        crc = crc_of(crc, word);
        program(at + 8 + i, word);
    }
    program(at + 4, head);
    program(at, ~crc);
    io_put(FLASH_CR, FLASH_LOCK);
    return head_of(place) == head ? 0 : HAL_EDATA;
}
