/* traps.c - divisions by zero and accesses that are not aligned, with the traps for them (CCR) off and on. */
#include "cortex.h"

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}
static char report[8000];
static uint32_t length;
static void show(uint32_t v) {
    for (int i = 28; i >= 0; i -= 4)
        report[length++] = "0123456789abcdef"[v >> i & 15];
    report[length++] = ' ';
}

#define CCR CORTEX_REG(0xe000ed14)
#define SHCSR CORTEX_REG(0xe000ed24)
#define CFSR CORTEX_REG(0xe000ed28)

__attribute__((used)) static void failed(uint32_t *frame) {
    const uint16_t *at = (const uint16_t *)(uintptr_t)frame[6];
    report[length++] = '!';
    show(CFSR);
    show(*at);
    CFSR = CFSR;
    /* Goes on behind it. In an IT block the state moves on, too. */
    frame[6] += *at >> 11 >= 0x1d ? 4 : 2;
    uint32_t it = (frame[7] >> 25 & 3) | (frame[7] >> 8 & 0xfc);
    it = it & 7 ? (it & 0xe0) | (it << 1 & 0x1f) : 0;
    frame[7] = (frame[7] & ~0x0600fc00u) | (it & 3) << 25 | (it & 0xfc) << 8;
}
__attribute__((naked)) void UsageFault_Handler(void) {
    __asm__ volatile("mrs r0, msp\n b failed");
}

static uint32_t words[8] = {0x03020100, 0x07060504, 0x0b0a0908, 0x8f8e8d8c, 0x13121110, 5, 6, 7};
static const uint32_t fixed[4] = {0xa3a2a1a0, 0xa7a6a5a4, 0xabaaa9a8, 0xafaeadac};

#define LOAD(name, from)                                                                                               \
    ({                                                                                                                 \
        uint32_t v_ = 0x55555555;                                                                                      \
        __asm__ volatile(name " %0, [%1]" : "+r"(v_) : "r"(from) : "memory");                                          \
        show(v_);                                                                                                      \
    })
#define STORE(name, to, value) __asm__ volatile(name " %0, [%1]" : : "r"(value), "r"(to) : "memory")
/* Without the barrier QEMU 8.2 forgets what was written to registers right before the trap. */
#define DIVIDE(name, a, b)                                                                                             \
    ({                                                                                                                 \
        uint32_t v_ = 0x66666666;                                                                                      \
        __asm__ volatile("isb\n " name " %0, %1, %2" : "+r"(v_) : "r"(a), "r"(b));                                     \
        show(v_);                                                                                                      \
    })

__attribute__((noinline)) static void all(uint32_t zero) {
    uintptr_t ram = (uintptr_t)words, flash = (uintptr_t)fixed;
    for (uint32_t i = zero; i < 4; i++) {
        LOAD("ldr", ram + i);
        LOAD("ldrh", ram + i);
        LOAD("ldrsh", ram + 12 + i);
        LOAD("ldrb", ram + i);
        LOAD("ldr", flash + i);
        LOAD("ldrh", flash + i);
        STORE("str", ram + 16 + i, 0x71727374 + i);
        STORE("strh", ram + 21 + i, 0x8182 + i);
        STORE("strb", ram + 27 + i, 0x91 + i);
        DIVIDE("udiv", 1000 + i, i);
        DIVIDE("sdiv", -1000 - i, i);
        report[length++] = '\n';
    }
    for (int i = 0; i < 8; i++)
        show(words[i]);
    uint32_t a = 7, b = 9;
    __asm__ volatile(
        "isb\n cmp %2, #0\n ittee eq\n udiveq %0, %0, %2\n addeq %0, #1\n subne %0, #1\n sdivne %1, %1, %2\n"
        " cmp %2, #1\n ite eq\n sdiveq %1, %1, %2\n addne %1, #3"
        : "+r"(a), "+r"(b)
        : "r"(zero)
        : "cc");
    show(a);
    show(b);
    report[length++] = '\n';
}

int main(void) {
    static const uint16_t ways[] = {0x200, 0x210, 0x208, 0x218, 0x200};
    SHCSR |= 7 << 16;
    for (int i = 0; i < 5; i++) {
        CCR = ways[i];
        cortex_sync();
        show(CCR);
        all(0);
    }
    CCR = 0x200;
    cortex_sync();
    uint32_t file = debugger(1, (const uint32_t[]){(uint32_t)(uintptr_t) ":tt", 4, 3});
    debugger(5, (const uint32_t[]){file, (uint32_t)(uintptr_t)report, length});
    debugger(0x18, (const void *)0x20026);
    return 0;
}
