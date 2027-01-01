/* bus_loader_chip.h - what the loader and the program it starts know of an STM32G431, and of each other; not for
 * programs. RM is RM0440 Rev 8. Each of the two has its own copy of these functions, for the loader stays when
 * the program is replaced: what stands here about the letter and the frames can never change. */
#ifndef BUS_LOADER_CHIP_H
#define BUS_LOADER_CHIP_H

#include "bus_loader.h"
#include "stm32.h"

#define FLASH_BASE 0x08000000u
enum { PAGE_BYTES = 2048, PROGRAM_PAGE = 4, IMAGE_PAGE = 33, AREA = 29 * PAGE_BYTES };
#define PROGRAM (FLASH_BASE + PAGE_BYTES * PROGRAM_PAGE)
#define IMAGE (FLASH_BASE + PAGE_BYTES * IMAGE_PAGE)
enum { VECTORS_AT = 512 };

/* FLASH_SR and FLASH_CR, RM 5.7.4 and 5.7.5 */
#define FLASH_ERRORS 0xc3fau
#define FLASH_BSY BIT(16)
#define FLASH_PG BIT(0)
#define FLASH_PER BIT(1)
#define FLASH_STRT BIT(16)
#define FLASH_LOCK BIT(31)
#define FLASH_REST BIT(30) /* OPTLOCK, which stays set */
#define ECCD BIT(31)       /* of FLASH_ECCR */
/* FLASH_ACR */
#define DCEN BIT(10)
#define DCRST BIT(12)

/* RM chapter 16 */
#define CRC_DR 0x40023000u
#define CRC_CR 0x40023008u
#define CRC_CLOCK BIT(12) /* in RCC_AHB1ENR */
#define CRC_BYTES_FIRST_LOWEST (BIT(7) | 3u << 5 | BIT(0))

#define IWDG_KR 0x40003000u
#define IWDG_PR 0x40003004u
#define IWDG_RLR 0x40003008u
#define BY_ITSELF (BIT(28) | BIT(29) | BIT(30)) /* in RCC_CSR: software and the two watchdogs */
#define UNIQUE 0x1fff7590u
#define VTOR 0xe000ed08u

/* The last bytes of the RAM, where a reset leaves them: what the two programs tell each other. Two words, the
 * second one the first one turned round, for after power-up anything can stand there. */
#define LETTER 0x20007ff0u
#define LETTER_MARK 0x4c4f0000u
enum { ENTER = 1, STARTED = 2, WELL = 4 };

static inline uint32_t letter(void) {
    uint32_t word = io_get(LETTER);
    return io_get(LETTER + 4) == ~word && (word & 0xffff0000u) == LETTER_MARK ? word & 0xffff : 0;
}
static inline void letter_write(uint32_t what) {
    io_put(LETTER, LETTER_MARK | what);
    io_put(LETTER + 4, ~(LETTER_MARK | what));
}

static inline void feed(void) {
    io_put(IWDG_KR, 0xaaaa);
}

static inline void start_anew(void) {
    io_barrier();
    io_put(SCB_AIRCR, SYSRESETREQ);
    for (;;)
        io_sleep();
}

/* 24 of the bits of a CRC-32 over the unique number. Two of 30 chips have the same ones in one machine of 40000. */
static inline uint32_t serial_of_chip(void) {
    uint32_t crc = ~0u;
    for (uint32_t at = UNIQUE; at < UNIQUE + 12; at += 4) {
        crc ^= io_get(at);
        for (int i = 0; i < 32; i++)
            crc = crc >> 1 ^ (crc & 1 ? 0xedb88320u : 0);
    }
    crc &= LOADER_SERIAL;
    return crc ? crc : 1;
}

/* ------------------------------------------------------------- what both say */

static inline void put32(uint8_t *to, uint32_t value) {
    for (int i = 0; i < 4; i++)
        to[i] = (uint8_t)(value >> 8 * i);
}
static inline uint32_t get32(const uint8_t *from) {
    return from[0] | (uint32_t)from[1] << 8 | (uint32_t)from[2] << 16 | (uint32_t)from[3] << 24;
}

/* STATUS: flags, error and protocol in bytes 1 to 3, then from byte 4 on next, version, crc and names */
static inline void status_frame(hal_can_frame *to, const loader_names *is_for, uint32_t serial, uint32_t flags,
                                uint32_t error, uint32_t next, uint32_t version, uint32_t crc) {
    to->id = LOADER_FROM_NODE | serial;
    to->extended = to->fd = to->fast = true;
    to->remote = false;
    to->length = 64;
    for (int i = 0; i < 64; i++)
        to->data[i] = 0;
    to->data[0] = LOADER_STATUS;
    to->data[1] = (uint8_t)flags;
    to->data[2] = (uint8_t)error;
    to->data[3] = LOADER_PROTOCOL;
    put32(to->data + 4, next);
    put32(to->data + 8, version);
    put32(to->data + 12, crc);
    for (int i = 0; i < LOADER_NAMES; i++)
        to->data[16 + i] = (uint8_t)((const char *)is_for)[i];
}

#endif
