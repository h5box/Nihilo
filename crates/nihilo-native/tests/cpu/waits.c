/* waits.c - waits in the ways firmware does, and an interrupt that changes under the
 * hands of whoever waits what he looks at: it stops the counter, sets it, lets it run
 * at another pace, changes the clock, the flag, the level, and words of RAM. */
#include "chip_registers.h"
#include "firmware.h"

#include <stdbool.h>

/* From waits.rs, which writes loops at random; if they are in RAM, the instructions of 4 bytes
 * in them that may change, and a 0 behind these. */
void loops(void);
extern uint16_t *const changing[];
/* A sum of all that is seen, and what the loops look at. */
volatile uint32_t words[9];
static volatile uint32_t ticks;
static uint32_t seed = 1;

static uint32_t random(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    return seed ^= seed << 5;
}

static void add(uint32_t value) {
    words[0] = (words[0] << 5 | words[0] >> 27) ^ value;
}

/* Another number to add, or two instructions that do nothing; and back again, but not while
 * the program is between the two. */
static void rewrite(uint32_t some) {
    static uint16_t was[2], *at;
    uint32_t n = 0, pc;
    __asm__ volatile("csrr %0, mepc" : "=r"(pc));
    while (changing[n])
        n++;
    if (!n || (at && pc == (uint32_t)(at + 1)))
        return;
    if (at) {
        at[0] = was[0];
        at[1] = was[1];
    }
    at = changing[some / 4 % n];
    was[0] = at[0];
    was[1] = at[1];
#ifdef __riscv_compressed
    if (some & 1)
        at[0] = at[1] = 1;
#endif
    if (some & 2)
        at[1] ^= 1 << 4;
}

/* Never for long without a counter that runs. */
static void change(uint32_t kind, uint32_t some) {
    switch (kind) {
    case 0:
        CHIP(REG_COUNT) = some & 1 ? some : 0 - some % 2000;
        break;
    case 1:
        CHIP(REG_PACE) = 0;
        break;
    case 2:
        CHIP(REG_PACE) = 1 + some % 3;
        break;
    case 3:
        CHIP(REG_SPEED) = (some % 3 + 1) | (some / 3 % 4) << 8;
        break;
    case 4:
        CHIP(REG_FLAG) = some % 3000;
        break;
    case 5:
        words[1 + some % 8] = some / 8;
        break;
    case 6:
        CHIP(REG_LEVEL) = some;
        break;
    case 7:
        CHIP(REG_GATE) = some & 1;
        break;
    case 8:
    case 9:
        rewrite(some);
        break;
    default:
        CHIP(REG_PACE) = 1;
    }
}

__attribute__((interrupt("machine"), aligned(4))) static void handler(void) {
    uint32_t cause;
    __asm__ volatile("csrr %0, mcause" : "=r"(cause));
    if (cause == 0x80000007) {
        ticks++;
        uint32_t some = random(), next = 3000 + random() % 9000;
        change(some % 16, some / 16);
        /* Last of all, so that the program gets on however slow the clock is. */
        CHIP(REG_TIMER) = next;
        CHIP(REG_ACK) = 1;
    } else {
        CHIP(REG_ACK) = 2;
        change(4 + (cause & 1), random());
    }
}

/* ------------------------------------------------------- like people do it */

static void turns(uint32_t cycles) {
    uint32_t start = CHIP(REG_COUNT);
    while (CHIP(REG_COUNT) - start < cycles)
        ;
}
static void until(uint32_t end) {
    while ((int32_t)(CHIP(REG_COUNT) - end) < 0)
        ;
}
/* False when it takes too long. */
static bool flagged(uint32_t cycles) {
    uint32_t start = CHIP(REG_COUNT);
    while (!(CHIP(REG_FLAG) & 1))
        if (CHIP(REG_COUNT) - start > cycles)
            return false;
    return true;
}
static uint32_t rounds(uint32_t most) {
    uint32_t n = 0;
    while (!CHIP(REG_FLAG) && ++n < most)
        ;
    return n;
}
static uint32_t rounds_down(uint32_t n) {
    while (--n && !(CHIP(REG_FLAG) & 1))
        ;
    return n;
}
__attribute__((noinline)) static bool ready(void) {
    return CHIP(REG_FLAG);
}
static uint32_t bytes(void) {
    uint32_t n = 0;
    while (!*(volatile uint8_t *)REG_FLAG)
        n += 3;
    return n;
}
static uint32_t level(uint32_t most) {
    uint32_t before = CHIP(REG_LEVEL), n = 0;
    while (CHIP(REG_LEVEL) == before && ++n < most)
        ;
    return n;
}
static void idle(uint32_t n) {
    while (n--)
        __asm__ volatile("nop");
}
static void next_tick(void) {
    uint32_t t = ticks;
    while (ticks == t)
        ;
}

int main(void) {
    __asm__ volatile("csrw mtvec, %0\ncsrw mie, %1\ncsrsi mstatus, 8" : : "r"(handler), "r"(1 << 7 | 1 << 11));
    CHIP(REG_PACE) = 1;
    CHIP(REG_TIMER) = 3000;
    for (uint32_t i = 0; i < TURNS; i++) {
        turns(random() % 300);
        until(CHIP(REG_COUNT) + random() % 300);
        CHIP(REG_FLAG) = random() % 4000;
        add(flagged(random() % 300));
        CHIP(REG_FLAG) = random() % 4000;
        add(rounds(random() % 100));
        CHIP(REG_FLAG) = random() % 4000;
        add(rounds_down(random() % 100));
        CHIP(REG_FLAG) = random() % 2000;
        while (!ready())
            ;
        CHIP(REG_FLAG) = random() % 2000;
        add(bytes());
        add(level(random() % 2000));
        idle(random() % 100);
        next_tick();
        add(CHIP(REG_NOW));
        add(CHIP(REG_COUNT));
    }
    loops();
    __asm__ volatile("csrci mstatus, 8\ncsrw mtvec, x0");
    CHIP(REG_TIMER) = 0;
    put((const void *)words, sizeof words);
    return 42;
}
