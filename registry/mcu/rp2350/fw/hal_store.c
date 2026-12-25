/* hal_store.c - see hal_store.h, for the flash inside an RP2354A.
 *
 * The functions of the ROM write it (DS 5.4.8). Until they are ready nothing can be read from the flash, where this
 * program and the handlers of its interrupts are, so no interrupt comes in between; the ROM returns to a program in the
 * flash because it leaves that readable, if slowly.
 *
 * Two sectors at the end of the flash take turns: a block goes to the one that does not hold the last. A sector begins
 * with a checksum of all the rest and a word with the length of the block and a number that grows with every block; the
 * page with both is programmed last. */
#include "hal_mcu.h"
#ifdef HAL_HAS_STORE
#include "hal_store.h"
#include "rp2350.h"

enum { SECTOR_BYTES = 4096, PAGE_BYTES = 256, HEAD_BYTES = 8 };
/* From the start of the flash; rp2354a.ld keeps the program out. */
#define FIRST_SECTOR (0x200000u - 2 * SECTOR_BYTES)
#define FLASH 0x10000000u
_Static_assert((HAL_STORE_BYTES + HEAD_BYTES) % PAGE_BYTES == 0, "whole pages");

/* DS 12.14.6: how QMI reads the flash */
#define QMI_M0_TIMING 0x400d000cu
#define QMI_M0_RCMD 0x400d0014u

/* Number << 12 | length: a sector bears 100 000 erasures. */
#define LENGTH(head) ((head) & 0xfffu)
#define NUMBER(head) ((head) >> 12)

/* CRC-32 of IEEE 802.3 over one more word */
static uint32_t crc_of(uint32_t crc, uint32_t word) {
    crc ^= word;
    for (int i = 0; i < 32; i++)
        crc = crc >> 1 ^ (crc & 1 ? 0xedb88320u : 0);
    return crc;
}

/* The head of a sector, or 0 if it holds no block. */
static uint32_t head_of(uint32_t sector) {
    uint32_t from = FLASH + sector, head = io_get(from + 4), length = LENGTH(head);
    if (length > HAL_STORE_BYTES || !NUMBER(head))
        return 0;
    uint32_t crc = crc_of(~0u, head);
    for (uint32_t i = 0; i < length; i += 4)
        crc = crc_of(crc, io_get(from + HEAD_BYTES + i));
    return io_get(from) == ~crc ? head : 0;
}

/* The sector with the last block and its head, which is 0 if there is none. */
static uint32_t last_sector(uint32_t *head) {
    uint32_t first = head_of(FIRST_SECTOR), second = head_of(FIRST_SECTOR + SECTOR_BYTES);
    bool later = NUMBER(second) > NUMBER(first);
    *head = later ? second : first;
    return FIRST_SECTOR + (later ? SECTOR_BYTES : 0);
}

int hal_store_read(void *to, size_t n) {
    uint32_t head, from = FLASH + last_sector(&head) + HEAD_BYTES, word = 0;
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

/* Erases a sector, or programs a page of it, and leaves the flash as fast as it was. */
static void flash_does(uint32_t at, const uint8_t *page) {
    /* DS 5.4.8.7: the ways to read that the ROM can set up, by their commands */
    uint32_t command = io_get(QMI_M0_RCMD) & 0xff, divider = io_get(QMI_M0_TIMING) & 0xff;
    uint32_t mode = command == 0xeb ? 3 : command == 0xbb ? 2 : command == 0x0b ? 1 : 0;
    uint32_t old = io_irq_off();
    io_rom("IF", 0, 0, 0, 0); /* connect_internal_flash */
    io_rom("EX", 0, 0, 0, 0); /* flash_exit_xip */
    if (page)
        io_rom("RP", at, io_address(page), PAGE_BYTES, 0); /* flash_range_program */
    else
        io_rom("RE", at, SECTOR_BYTES, SECTOR_BYTES, 0x20); /* flash_range_erase */
    io_rom("FC", 0, 0, 0, 0);                               /* flash_flush_cache */
    io_rom("XM", mode, divider, 0, 0);                      /* flash_select_xip_read_mode */
    io_irq_restore(old);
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
    uint32_t head, sector = last_sector(&head) ^ SECTOR_BYTES;
    head = (NUMBER(head) + 1) << 12 | (uint32_t)n;
    uint32_t crc = crc_of(~0u, head);
    for (uint32_t i = 0; i < n; i += 4)
        crc = crc_of(crc, word_at(from, n, i));
    /* Always, for a sector can look blank whose erasing has lost its supply. */
    flash_does(sector, NULL);
    for (uint32_t at = (uint32_t)(HEAD_BYTES + n - 1) / PAGE_BYTES * PAGE_BYTES;; at -= PAGE_BYTES) {
        uint8_t page[PAGE_BYTES];
        for (uint32_t i = 0; i < PAGE_BYTES; i += 4) {
            uint32_t word = at + i == 0 ? ~crc : at + i == 4 ? head : word_at(from, n, at + i - HEAD_BYTES);
            for (uint32_t k = 0; k < 4; k++)
                page[i + k] = (uint8_t)(word >> 8 * k);
        }
        flash_does(sector + at, page);
        if (!at)
            break;
    }
    return head_of(sector) == head ? 0 : HAL_EDATA;
}

#endif
