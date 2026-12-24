/* storm.c - exceptions in random order. Whatever runs, the program or a handler, takes the next steps:
 * it lets exceptions wait, enables them, changes priorities and masks, calls and fails. Each entry and
 * each step says what the core's registers show. Two cores that agree say the same. */
#include "cortex.h"

#ifndef SEED
#define SEED 1
#endif
#ifndef STEPS
#define STEPS 1500
#endif

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}

/* The core does not notice when the debugger takes this. */
#define ROOM 0x2000
static char report[ROOM];
static uint32_t length, file;
static void flush(void) {
    if (!file)
        file = debugger(1, (const uint32_t[]){(uint32_t)(uintptr_t) ":tt", 4, 3});
    debugger(5, (const uint32_t[]){file, (uint32_t)(uintptr_t)report, length});
    length = 0;
}
static void letter(char c) {
    report[length++] = c;
}
static void show(uint32_t v) {
    letter(' ');
    int digits = 1;
    while (digits < 8 && v >> 4 * digits)
        digits++;
    while (digits--)
        letter("0123456789abcdef"[v >> 4 * digits & 15]);
}

static uint32_t seed = SEED * 0x9e3779b9u + 1, steps;
static uint32_t any(uint32_t below) {
    seed ^= seed << 13, seed ^= seed >> 17, seed ^= seed << 5;
    return (seed >> 8) % below;
}

#define READ_SPECIAL(name)                                                                                             \
    ({                                                                                                                 \
        uint32_t v_;                                                                                                   \
        __asm__ volatile("mrs %0, " #name : "=r"(v_));                                                                 \
        v_;                                                                                                            \
    })
#define WRITE_SPECIAL(name, value) __asm__ volatile("msr " #name ", %0\n isb" : : "r"(value) : "memory")

#define SHCSR CORTEX_REG(0xe000ed24)
#define CFSR CORTEX_REG(0xe000ed28)
#define HFSR CORTEX_REG(0xe000ed2c)
#define SHPR(n) CORTEX_REG(0xe000ed18 + 4 * (n))
#define AIRCR CORTEX_REG(0xe000ed0c)

/* Writes a word with all registers full that an exception has to save, and tells what came of them. */
uint32_t poke(uint32_t value, volatile uint32_t *where, uint32_t with);
__asm__(".text\n .thumb_func\n .globl poke\npoke:\n"
        " push {r4, r5, r6, lr}\n"
        " mov r12, r2\n"
        " movs r3, #13\n"
        " mov r4, sp\n"
        " mov lr, r4\n"
#ifdef __ARM_FP
        " vmov s0, r2\n vmov s7, r2\n vmov s15, r2\n vmov s16, r2\n vmsr fpscr, r3\n"
        " msr apsr_nzcvqg, r2\n"
#else
        " cmp r2, #100\n"
#endif
        " str r0, [r1]\n"
        " dsb\n"
        " isb\n"
        " mrs r5, apsr\n"
        " mov r6, sp\n"
        " subs r4, r4, r6\n"
        " add r4, lr\n"
        " adds r4, r4, r0\n"
        " eors r4, r1\n"
        " adds r4, r4, r2\n"
        " add r4, r12\n"
        " eors r4, r3\n"
        " adds r4, r4, r5\n"
#ifdef __ARM_FP
        " vmov r5, s0\n eors r4, r5\n vmov r5, s7\n adds r4, r4, r5\n vmov r5, s15\n eors r4, r5\n"
        " vmov r5, s16\n adds r4, r4, r5\n vmrs r5, fpscr\n eors r4, r5\n"
#endif
        " mov r0, r4\n"
        " pop {r4, r5, r6, pc}\n");

/* With a stack that is no multiple of 8. */
uint32_t poke_askew(uint32_t value, volatile uint32_t *where, uint32_t with);
__asm__(".text\n .thumb_func\n .globl poke_askew\npoke_askew:\n"
        " push {r4, lr}\n sub sp, #4\n bl poke\n add sp, #4\n pop {r4, pc}\n");

static void step(char who) {
    static const uint8_t levels[] = {0x00, 0x40, 0x80, 0xc0, 0x10, 0x50, 0x90, 0xf0};
    uint32_t what = any(24), n = any(32), level = levels[any(__ARM_ARCH >= 7 ? 8 : 4)], got = 0;
    uint32_t now = READ_SPECIAL(ipsr);
    uint32_t (*write)(uint32_t, volatile uint32_t *, uint32_t) = any(2) ? poke : poke_askew;
    if (length > ROOM / 2)
        flush();
    steps++;
    letter(who);
    show(what);
    switch (what) {
    case 0 ... 5: /* lets an interrupt wait */
        got = write(1u << n, &CORTEX_REG(0xe000e200), seed);
        break;
    case 6: /* or no more */
        got = write(1u << n | 1u << (n ^ 7), &CORTEX_REG(0xe000e280), seed);
        break;
    case 7 ... 9:
        got = write(seed | seed >> 9, &CORTEX_REG(0xe000e100), seed);
        break;
    case 10:
        got = write(1u << n | 1u << (n ^ 3), &CORTEX_REG(0xe000e180), seed);
        break;
    case 11 ... 13: { /* four priorities at once */
        uint32_t others = levels[any(4)];
        got = write(level | others << 8 | (others ^ 0x80) << 16 | (level ^ 0xc0) << 24,
                    &CORTEX_REG(0xe000e400 + 4 * (n / 4)), seed);
        break;
    }
    case 14: /* SVCall; PendSV and SysTick; the faults */
        got = write(n % 3 == 0   ? level << 24
                    : n % 3 == 1 ? level << 16 | (level ^ 0x40) << 24
                                 : level | (level ^ 0x80) << 8 | (level ^ 0xc0) << 16,
                    &SHPR(__ARM_ARCH >= 7 || n % 3 < 2 ? (n % 3 + 1) % 3 : 1), seed);
        break;
    case 15 ... 16: /* PendSV, SysTick, NMI; or no more */
        got = write(n < 12   ? 1u << 28
                    : n < 22 ? 1u << 26
                    : n < 25 ? 1u << 31
                    : n < 29 ? 1u << 27
                             : 1u << 25,
                    &CORTEX_ICSR, seed);
        break;
    case 17:
        WRITE_SPECIAL(primask, n < 8);
        break;
    case 18:
        /* As a fault it would come where none is allowed, and the core gives up. */
        if (now == 2 || now == 3)
            break;
#if __ARM_ARCH >= 7
        if (READ_SPECIAL(faultmask))
            break;
#endif
        __asm__ volatile("svc 1\n isb" : : : "memory");
        break;
#if __ARM_ARCH >= 7
    case 19:
        if (n < 20)
            WRITE_SPECIAL(basepri, level);
        else if (n < 28)
            WRITE_SPECIAL(basepri_max, level);
        else if (now != 2 && now != 3) /* there it cannot be set (B5.2.3), but QEMU does */
            WRITE_SPECIAL(faultmask, n & 1);
        break;
    case 20:
        got = write(0x05fa0000 | n % 8 << 8, &AIRCR, seed);
        break;
    case 21: /* the faults of their own */
        got = write((SHCSR & ~(7u << 16)) | n % 8 << 16, &SHCSR, seed);
        break;
    case 22:
        if (now == 2 || now == 3 || READ_SPECIAL(faultmask))
            break;
        __asm__ volatile("udf 0\n isb" : : : "memory");
        break;
    case 23:
        CORTEX_REG(0xe000ef00) = n; /* STIR */
        cortex_sync();
        break;
#endif
    }
    show(got);
    show(READ_SPECIAL(primask) | READ_SPECIAL(control) << 4);
    show(CORTEX_ICSR & ~(now ? 0 : 1u << 11)); /* RETTOBASE says nothing outside of handlers */
    show(CORTEX_REG(0xe000e200));
#if __ARM_ARCH >= 7
    show(READ_SPECIAL(basepri) | READ_SPECIAL(faultmask) << 8);
    show(CORTEX_REG(0xe000e300));
    show(SHCSR);
    show(CORTEX_REG(0xe000e400 + 4 * (n / 4)));
#endif
    letter('\n');
}

__attribute__((used)) static void handle(uint32_t back, uint32_t *frame) {
    uint32_t who = READ_SPECIAL(ipsr);
    letter('>');
    show(who);
    show(back);
    show((uint32_t)(uintptr_t)frame);
    show(frame[7]);
    show(CORTEX_ICSR);
    /* An instruction that failed is not tried again. */
    const uint16_t *at = (const uint16_t *)(uintptr_t)frame[6];
    if (who == 3 || who == 6) {
#if __ARM_ARCH >= 7
        show(CFSR);
        show(HFSR);
        CFSR = CFSR, HFSR = HFSR;
#endif
        show(*at >> 8 == 0xde);
        frame[6] += *at >> 8 == 0xde ? 2 : 0;
    }
    letter('\n');
    for (uint32_t n = any(4); n && steps < STEPS; n--)
        step('-');
    letter('<');
    show(who);
    letter('\n');
}

__attribute__((naked, used)) static void enter(void) {
    __asm__ volatile(
        "movs r0, #4\n mov r1, lr\n tst r0, r1\n beq 1f\n mrs r1, psp\n b 2f\n1: mrs r1, msp\n2: mov r0, lr\n"
        " push {r4, lr}\n bl handle\n pop {r4, pc}");
}
#define SAME(name) __attribute__((alias("enter"))) void name(void);
SAME(NMI_Handler)
SAME(HardFault_Handler)
SAME(MemManage_Handler)
SAME(BusFault_Handler)
SAME(UsageFault_Handler)
SAME(SVC_Handler)
SAME(DebugMon_Handler)
SAME(PendSV_Handler)
SAME(SysTick_Handler)
SAME(First_IRQHandler)
SAME(Line_IRQHandler)
SAME(Last_IRQHandler)
SAME(Other_IRQHandler)

__attribute__((used)) static void storm(void) {
    while (steps < STEPS)
        step('=');
    flush();
    debugger(0x18, (const void *)0x20026);
}

int main(void) {
    static uint32_t own[1024] __attribute__((aligned(8)));
    /* The program has a stack of its own in every other run. */
    if (SEED % 2)
        storm();
    __asm__ volatile("msr psp, %0\n movs r0, #2\n msr control, r0\n isb\n bl storm"
                     :
                     : "r"(own + 1024)
                     : "r0", "memory");
    return 0;
}
