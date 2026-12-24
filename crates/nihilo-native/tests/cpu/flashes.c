/* Firmware that writes the flash behind itself, from flash and from RAM, while interrupts come. RAM has a
 * second copy of everything it has written. A write takes 7 us, and until then the old bytes stand there. */
#include "chip_registers.h"
#include "firmware.h"

enum { BYTES = 8192, BEHIND = 0x20000 - BYTES, WRITE_NS = 7000 };
#define FLASH ((volatile uint8_t *)BEHIND)

#define CHECK(is)                                                                                                      \
    do {                                                                                                               \
        if (!(is))                                                                                                     \
            fail(__LINE__);                                                                                            \
    } while (0)

/* A system call is one only without a handler. */
__attribute__((noinline)) static void no_interrupts(void) {
#ifdef __riscv
    __asm__ volatile("csrci mstatus, 8\ncsrw mtvec, zero");
#endif
}
__attribute__((noreturn, noinline)) static void fail(uint32_t line) {
    no_interrupts();
    leave(1000 + line);
}

static uint8_t copy[BYTES];
static volatile uint32_t ticks;
static uint32_t polls;

#ifdef __riscv
__attribute__((interrupt, aligned(4))) static void handler(void) {
    CHIP(REG_ACK) = 3;
    ticks++;
}
static void interrupts(void) {
    __asm__ volatile("csrw mtvec, %0\ncsrw mie, %1\ncsrsi mstatus, 8" : : "r"(handler), "r"(1 << 7 | 1 << 11));
    CHIP(REG_TIMER) = 11300;
}
#endif

static uint32_t next(void) {
    static uint32_t state = 1;
    state ^= state << 13;
    state ^= state >> 17;
    return state ^= state << 5;
}

/* What code in RAM does behind a store. */
enum { NOTHING, POLL, READ, WAYS };
static uint32_t value_at(uint32_t at, uint32_t bytes);

/* Gives how often the flash was still busy, or what it read. */
__attribute__((section(".ramcode"), noinline)) static uint32_t from_ram(uint32_t at, uint32_t value, uint32_t bytes,
                                                                        uint32_t then) {
    uint32_t found = 0;
    if (bytes == 1)
        FLASH[at] = (uint8_t)value;
    else if (bytes == 2)
        *(volatile uint16_t *)(FLASH + at) = (uint16_t)value;
    else
        *(volatile uint32_t *)(FLASH + at) = value;
    if (then == POLL)
        while (CHIP(REG_BUSY))
            found++;
    if (then == READ)
        found = *(volatile uint32_t *)(FLASH + (at & ~3u));
    return found;
}

static void from_flash(uint32_t at, uint32_t value, uint32_t bytes) {
    if (bytes == 1)
        FLASH[at] = (uint8_t)value;
    else if (bytes == 2)
        *(volatile uint16_t *)(FLASH + at) = (uint16_t)value;
    else
        *(volatile uint32_t *)(FLASH + at) = value;
}

static uint32_t value_at(uint32_t at, uint32_t bytes) {
    uint32_t value = 0;
    for (uint32_t i = 0; i < bytes; i++)
        value |= (uint32_t)copy[at + i] << 8 * i;
    return value;
}

static void write(uint32_t at, uint32_t value, uint32_t bytes, uint32_t how) {
    uint32_t begun = CHIP(REG_NOW);
    uint32_t found = how < WAYS ? from_ram(at, value, bytes, how) : (from_flash(at, value, bytes), 0);
    uint32_t lasted = CHIP(REG_NOW) - begun;
    for (uint32_t i = 0; i < bytes; i++)
        copy[at + i] = (uint8_t)(value >> 8 * i);
    /* Whoever comes back to flash has waited, and only once: the way there and a few interrupts take less
     * than another write. */
    CHECK(lasted >= WRITE_NS && lasted < 2 * WRITE_NS);
    if (how == POLL)
        polls += found; /* fewer if an interrupt comes, whose handler is in flash */
    if (how == READ)
        CHECK(found == value_at(at & ~3u, 4));
    CHECK(!CHIP(REG_BUSY));
}

static void compare(void) {
    for (uint32_t at = 0; at < BYTES; at += 4)
        CHECK(*(volatile uint32_t *)(FLASH + at) == value_at(at, 4));
    for (uint32_t at = 1023; at < BYTES; at += 1024)
        CHECK(FLASH[at] == copy[at]);
#ifdef __ARM_FEATURE_UNALIGNED
    for (uint32_t at = 1021; at < BYTES - 4; at += 1024) {
        uint32_t value;
        __asm__ volatile("ldr %0, [%1]" : "=r"(value) : "r"(FLASH + at));
        CHECK(value == value_at(at, 4));
    }
#endif
}

int main(void) {
    memset(copy, 0xff, sizeof copy);
    compare();
#ifdef __riscv
    interrupts();
#endif
    for (uint32_t turn = 0; turn < 3; turn++) {
        /* Four of the eight pages can differ from the image, other ones each time. */
        for (uint32_t i = 0; i < 60; i++) {
            uint32_t r = next(), bytes = 1u << r % 3, page = (r >> 4 & 3) * 2 + (turn & 1);
            uint32_t at = page * 1024 + (i % 4 ? (r >> 8 & 1023) & ~(bytes - 1) : i % 8 ? 1024 - bytes : 0);
            write(at, next(), bytes, i % (WAYS + 1));
        }
        compare();
        for (uint32_t at = 0; at < BYTES; at += 4)
            if (value_at(at, 4) != UINT32_MAX)
                write(at, UINT32_MAX, 4, WAYS);
        compare();
    }
#ifdef __riscv
    CHECK(ticks > 100);
    /* Code that was not there before: addi a0, a0, 5 and ret. */
    write(64, 0x00550513, 4, WAYS);
    write(68, 0x00008067, 4, WAYS);
    CHECK(((uint32_t(*)(uint32_t))(BEHIND + 64))(37) == 42);
#endif
#ifdef TOO_MUCH
    for (uint32_t page = 0; page < 8; page++)
        from_flash(page * 1024, page, 4);
    *(volatile uint32_t *)((uint32_t)main & ~3u) = 0; /* and not a page of its own */
#endif
    CHECK(polls > 500);
    no_interrupts();
    return 42;
}
