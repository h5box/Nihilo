/* store.c - see hal_store.h.
 *
 * The program runs out of the flash that is written here, so what talks to it runs in RAM like all drivers, and
 * lets no interrupt come: until an erase or a program operation is over the flash answers nobody else. SPI1 is the
 * controller for this, beside the one of the cache. The manual leaves it out; its registers are as in
 * Espressif's soc/spi_mem_reg.h. The commands are those that every serial NOR flash knows.
 *
 * Two sectors at the end of the flash take turns: a block goes to the one that does not hold the last. A
 * sector begins with a checksum of all the rest and a word with the length of the block and a number that
 * grows with every block; both are programmed last. */
#include "esp32c3.h"
#include "hal_mcu.h"
#include "hal_store.h"
#include "irq.h"

#define SECTOR_BYTES 4096u
#define FIRST_SECTOR (0x400000u - 2 * SECTOR_BYTES) /* link.ld keeps the program out of there */
#define BUFFER_BYTES 64u                            /* what one operation moves */
#define HEAD_WORDS 2u
_Static_assert(HAL_STORE_BYTES % BUFFER_BYTES + 4 * HEAD_WORDS == BUFFER_BYTES, "whole buffers");

enum { PROGRAM = 0x02, READ = 0x03, READ_STATUS = 0x05, WRITE_ENABLE = 0x06, ERASE_SECTOR = 0x20 };
#define BUSY BIT(0) /* of the status */

/* Number << 12 | length: a sector bears 100 000 erasures. */
#define LENGTH(head) ((head) & 0xfffu)
#define NUMBER(head) ((head) >> 12)

/* One transaction, whose data stand in the buffer. Inlined, for it may call nothing that is in flash. */
__attribute__((always_inline)) static inline void transact(uint32_t phases, uint32_t command, uint32_t bytes) {
    SPI1_USER = USR_COMMAND | phases;
    SPI1_USER2 = 7u << 28 | command; /* 8 bits */
    SPI1_MOSI_DLEN = SPI1_MISO_DLEN = 8 * bytes - 1;
    SPI1_CMD = SPI1_USR | (command == PROGRAM || command == ERASE_SECTOR ? SPI1_FLASH_PE : 0);
    /* Both go when the last bit is out, which is long before the flash is ready. */
    while (SPI1_CMD & (SPI1_USR | SPI1_FLASH_PE)) {
    }
}

__attribute__((noinline)) static void flash_does(uint32_t command, uint32_t at) {
    uint32_t before = hal_irq_off(), phases = command == READ ? USR_MISO : command == PROGRAM ? USR_MOSI : 0;
    if (command != READ)
        transact(0, WRITE_ENABLE, 1);
    SPI1_ADDR = at;
    transact(USR_ADDR | phases, command, BUFFER_BYTES);
    if (command != READ)
        do {
            for (uint32_t from = cycles_now(); cycles_now() - from < 80 * 10;) { /* 10 us */
            }
            /* While the flash is busy the controller drops what comes and leaves the buffer as it is: then this
             * stays, and no old word passes for an answer. */
            SPI1_W(0) = BUSY;
            transact(USR_MISO, READ_STATUS, 1);
        } while (SPI1_W(0) & BUSY);
    hal_irq_on(before);
}

/* The ROM has used the controller for the start and may have left it with two or four data lines. */
static void flash_begin(void) {
    SPI1_CTRL = SPI1_WP | SPI1_D_POL | SPI1_Q_POL; /* the lines rest high */
    SPI1_CLOCK = 3 << 16 | 1 << 8 | 3;             /* 80 MHz / 4 */
    SPI1_USER1 = 23u << 26;                        /* addresses of 24 bits */
}

/* CRC-32 of IEEE 802.3 over one more word */
static uint32_t crc_of(uint32_t crc, uint32_t word) {
    crc ^= word;
    for (int i = 0; i < 32; i++)
        crc = crc >> 1 ^ (crc & 1 ? 0xedb88320u : 0);
    return crc;
}

/* How many words of a sector are used, with zeros behind the last byte */
static uint32_t words_for(uint32_t length) {
    return HEAD_WORDS + (length + 3) / 4;
}

/* The head of a sector, or 0 if it holds no block. With `to` its bytes go there. */
static uint32_t head_of(uint32_t sector, uint8_t *to) {
    uint32_t head = 0, wanted = 0, crc = ~0u, words = HEAD_WORDS;
    for (uint32_t i = 0; i < words; i++) {
        if (i % (BUFFER_BYTES / 4) == 0)
            flash_does(READ, sector + 4 * i);
        uint32_t word = SPI1_W(i % (BUFFER_BYTES / 4));
        if (i == 0) {
            wanted = ~word;
            continue;
        }
        crc = crc_of(crc, word);
        if (i == 1) {
            head = word;
            if (LENGTH(head) > HAL_STORE_BYTES || !NUMBER(head))
                return 0;
            words = words_for(LENGTH(head));
        }
        for (uint32_t k = 0, byte = 4 * (i - HEAD_WORDS); to && i > 1 && k < 4 && byte + k < LENGTH(head); k++)
            to[byte + k] = (uint8_t)(word >> 8 * k);
    }
    return crc == wanted ? head : 0;
}

/* The sector with the last block and its head, which is 0 if there is none. */
static uint32_t last_sector(uint32_t *head) {
    flash_begin();
    uint32_t first = head_of(FIRST_SECTOR, 0), second = head_of(FIRST_SECTOR + SECTOR_BYTES, 0);
    bool later = NUMBER(second) > NUMBER(first);
    *head = later ? second : first;
    return FIRST_SECTOR + (later ? SECTOR_BYTES : 0);
}

int hal_store_read(void *to, size_t n) {
    uint32_t head, sector = last_sector(&head);
    if (!head || LENGTH(head) != n)
        return HAL_EDATA;
    head_of(sector, to);
    return 0;
}

int hal_store_write(const void *from, size_t n) {
    if (n > HAL_STORE_BYTES)
        return HAL_ERANGE;
    uint32_t head, sector = last_sector(&head) ^ SECTOR_BYTES, words = words_for(n);
    head = (NUMBER(head) + 1) << 12 | (uint32_t)n;
    /* Always, for a sector can look blank whose erasing has lost its supply. */
    flash_does(ERASE_SECTOR, sector);
    const uint8_t *bytes = from;
    uint32_t crc = crc_of(~0u, head);
    for (uint32_t i = HEAD_WORDS; i < words; i++) {
        uint32_t word = 0;
        for (uint32_t k = 0, at = 4 * (i - HEAD_WORDS); k < 4 && at + k < n; k++)
            word |= (uint32_t)bytes[at + k] << 8 * k;
        crc = crc_of(crc, word);
    }
    /* From the end to the beginning, so that what makes the block count comes last */
    for (uint32_t at = (words - 1) & ~(BUFFER_BYTES / 4 - 1);; at -= BUFFER_BYTES / 4) {
        for (uint32_t i = 0; i < BUFFER_BYTES / 4; i++) {
            uint32_t word = at + i == 0 ? ~crc : at + i == 1 ? head : 0;
            for (uint32_t k = 0, byte = 4 * (at + i - HEAD_WORDS); at + i > 1 && k < 4 && byte + k < n; k++)
                word |= (uint32_t)bytes[byte + k] << 8 * k;
            SPI1_W(i) = word;
        }
        flash_does(PROGRAM, sector + 4 * at);
        if (!at)
            break;
    }
    return head_of(sector, 0) == head ? 0 : HAL_EDATA;
}
