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
 * the program is between the two. Mostly it is an instruction near the program. */
static void rewrite(uint32_t some) {
    static uint16_t was[2], *at;
    uint32_t n = 0, before = 0, pc;
    __asm__ volatile("csrr %0, mepc" : "=r"(pc));
    while (changing[n])
        before += (uint32_t)changing[n++] < pc;
    if (!n || (at && pc == (uint32_t)(at + 1)))
        return;
    if (at) {
        at[0] = was[0];
        at[1] = was[1];
    }
    uint32_t near = before - (some >> 3 & 1);
    at = changing[some & 4 && near < n ? near : some / 16 % n];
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
        CHIP(REG_COUNT) = CHIP(REG_COUNT) + some % 8192 - 4096;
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

/* After each interrupt the program has some time for itself, however slow the clock is: the
 * next tick is that far away, and nobody listens to the line before it. */
__attribute__((interrupt("machine"), aligned(4))) static void handler(void) {
    uint32_t cause, line = 1 << 11, some = random(), next = 3000 + random() % 8192;
    __asm__ volatile("csrr %0, mcause" : "=r"(cause));
    if (cause == 0x80000007) {
        ticks++;
        change(some % 16, some / 16);
        __asm__ volatile("csrs mie, %0" : : "r"(line));
    } else {
        CHIP(REG_ACK) = 2;
        change(4 + some % 4, some / 4);
        __asm__ volatile("csrc mie, %0" : : "r"(line));
    }
    CHIP(REG_TIMER) = next;
    CHIP(REG_ACK) = 1;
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
/* These end at their start with what they have read in the round before, the first one also with
 * where its jump came from; the second one looks at nothing of it. */
static uint32_t last_seen(uint32_t rounds) {
    uint32_t count = 0, from = 0;
    __asm__ volatile("1: beqz %1, 2f\naddi %1, %1, -1\njal %2, 3f\n3: lw %0, (%3)\nbne %0, %4, 1b\n2:"
                     : "+r"(count), "+r"(rounds), "+r"(from)
                     : "r"(REG_COUNT), "r"(CHIP(REG_COUNT) - 1));
    return count ^ from;
}
static uint32_t last_read(uint32_t rounds) {
    uint32_t count = 0;
    __asm__ volatile("1: beqz %1, 2f\naddi %1, %1, -3\nlw %0, (%2)\naddi %1, %1, 2\nj 1b\n2:"
                     : "+r"(count), "+r"(rounds)
                     : "r"(REG_COUNT));
    return count;
}
/* What it compares with is another number from the second round on, which ends it. */
static uint32_t settles(uint32_t rounds) {
    uint32_t seen = 0;
    __asm__ volatile("1: beq %0, %2, 2f\naddi %0, %3, 3\naddi %1, %1, -1\nbnez %1, 1b\n2:"
                     : "+r"(seen), "+r"(rounds)
                     : "r"(7), "r"(4));
    return rounds;
}
/* Whatever a store gives others to do takes place at once as long as nobody could notice the core
 * meanwhile. Here that is over at the store itself, since the way back to it is the shortest;
 * nothing happens for a while behind each of these pieces. */
#define NOTHING ".rept 20\nnop\n.endr\nj 9f\n9:"
static void stores(uint32_t n) {
    __asm__ volatile("1: sw %0, (%1)\naddi %0, %0, -1\nbnez %0, 1b\n" NOTHING : "+r"(n) : "r"(REG_PIN) : "memory");
}
/* at a control register; */
static uint32_t control(void) {
    uint32_t value;
    __asm__ volatile("sw zero, (%1)\ncsrr %0, mie\n" NOTHING : "=r"(value) : "r"(REG_PIN) : "memory");
    return value;
}
/* at a read, though at the store its address was still that of the counter; */
static uint32_t turned(void) {
    uint32_t address = REG_COUNT;
    add(CHIP(REG_COUNT));
    __asm__ volatile("sw %1, (%2)\nadd %0, %0, %1\nlw %0, (%0)\n" NOTHING
                     : "+r"(address)
                     : "r"(REG_NOW - REG_COUNT), "r"(REG_PIN)
                     : "memory");
    return address;
}
/* and where the stack grows, straight behind the store or at the target of a jump. */
static void deeper(uint32_t by) {
    __asm__ volatile("sw %0, (%1)\nsub sp, sp, %0\nj 1f\n1: " NOTHING "\n"
                     "sw %0, (%1)\nj 2f\n2: sub sp, sp, %0\nj 3f\n3: " NOTHING "\n"
                     "add sp, sp, %0\nadd sp, sp, %0"
                     :
                     : "r"(by), "r"(REG_PIN)
                     : "memory");
}
/* Instructions that nobody has translated, since they stand between data: the flag is down for
 * long, and then no longer. */
uint32_t down_and_up(uint32_t flag, uint32_t ns);
__asm__(".data\n.balign 4\ndown_and_up:\nsw a1, (a0)\nlw a1, (a0)\nsw zero, (a0)\nlw a0, (a0)\nret\n.text");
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
    CHIP(REG_COUNT) = 0u - 2000;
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
        add(last_seen(random() % 100));
        add(last_read(random() % 100));
        add(settles(10 + random() % 100));
        stores(1 + random() % 10);
        add(control());
        add(turned());
        deeper(512 + 16 * i);
        add(down_and_up(REG_FLAG, 1 << 20));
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
