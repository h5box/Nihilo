/* guards.c - the registers of the memory protection unit after random writes, and on Armv8-M what TT tells of
 * addresses while the unit is on. No region covers what the program itself uses. */
#include "cortex.h"

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}
static char report[40000];
static uint32_t length;
static void letter(char c) {
    report[length++] = c;
}
static void show(uint32_t v) {
    letter(' ');
    for (int i = 28; i >= 0; i -= 4)
        letter("0123456789abcdef"[v >> i & 15]);
}
static uint32_t state = 12345;
static uint32_t random(void) {
    state ^= state << 13, state ^= state >> 17, state ^= state << 5;
    return state;
}

#define CTRL CORTEX_REG(0xe000ed94)
#define RNR CORTEX_REG(0xe000ed98)
#define PAIR(n) (*(volatile uint32_t(*)[2])(uintptr_t)(0xe000ed9cu + 8 * (n)))
#define MAIR(n) CORTEX_REG(0xe000edc0 + 4 * (n))

static void registers(void) {
    for (int round = 0; round < 60; round++) {
        uint32_t n = random() % 4, which = random() % 2, value = random();
        if (random() % 3 == 0)
            RNR = random() % 8;
#if __ARM_ARCH < 8
        if (!which)
            value &= ~8u; /* there are eight regions */
#else
        if (which)
            value &= ~0x10u; /* reserved before Armv8.1-M, and QEMU keeps it */
#endif
        PAIR(n)[which] = value;
        letter('\n');
        show(RNR);
        for (uint32_t i = 0; i < 4; i++) {
            show(PAIR(i)[0]);
            show(PAIR(i)[1]);
        }
    }
#if __ARM_ARCH >= 8
    MAIR(0) = random(), MAIR(1) = random();
    show(MAIR(0)), show(MAIR(1));
#endif
    for (uint32_t i = 0; i < 8; i++) {
        RNR = i;
        PAIR(0)[1] = 0;
    }
    letter('\n');
}

#if __ARM_ARCH >= 8
/* Which region, whether that is valid, and whether one may read and write */
#define TOLD 0x000d00ffu
#define ASK(how, address)                                                                                              \
    ({                                                                                                                 \
        uint32_t v_;                                                                                                   \
        __asm__ volatile(how " %0, %1" : "=r"(v_) : "r"(address));                                                     \
        v_ & TOLD;                                                                                                     \
    })
static void targets(uint32_t on) {
    CTRL = on;
    __asm__ volatile("dsb\n isb");
    letter('\n');
    show(CTRL);
    for (uint32_t block = 0; block <= 32; block++)
        for (uint32_t edge = 0; edge < 2; edge++) {
            uint32_t address = 0x60000000 + 64 * block - edge;
            show(ASK("tt", address));
            show(ASK("ttt", address));
        }
    show(ASK("tt", 0xe000ed00));
    show(ASK("ttt", 0xe000ed00));
    uint32_t mask = 1;
    __asm__ volatile("msr faultmask, %0\n isb" : : "r"(mask));
    show(ASK("tt", 0x60000000));
    show(ASK("tt", 0x600000c0));
    __asm__ volatile("msr faultmask, %0\n isb" : : "r"(0));
}
static void maps(void) {
    for (int round = 0; round < 8; round++) {
        for (uint32_t i = 0; i < 8; i++) {
            uint32_t from = random() % 32, blocks = random() % 6;
            RNR = i;
            PAIR(0)[0] = (0x60000000 + 64 * from) | (random() & 6);
            PAIR(0)[1] = (0x60000000 + 64 * (from + blocks) + (random() & 32)) | (random() % 4 != 0);
        }
        targets(0);
        targets(5);
        targets(7);
    }
    CTRL = 0;
}
#endif

int main(void) {
    registers();
#if __ARM_ARCH >= 8
    maps();
#endif
    letter('\n');
    uint32_t file = debugger(1, (const uint32_t[]){(uint32_t)(uintptr_t) ":tt", 4, 3});
    debugger(5, (const uint32_t[]){file, (uint32_t)(uintptr_t)report, length});
    debugger(0x18, (const void *)0x20026);
    return 0;
}
