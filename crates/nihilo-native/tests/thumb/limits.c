/* limits.c - the limits of the two stacks of Armv8-M: every way to move the stack pointer around one, and
 * exceptions for which there is no room. */
#include "cortex.h"

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}
static char report[16000];
static uint32_t length;
static void letter(char c) {
    report[length++] = c;
}
static void show(uint32_t v) {
    letter(' ');
    for (int i = 28; i >= 0; i -= 4)
        letter("0123456789abcdef"[v >> i & 15]);
}
#define READ_SPECIAL(name)                                                                                             \
    ({                                                                                                                 \
        uint32_t v_;                                                                                                   \
        __asm__ volatile("mrs %0, " #name : "=r"(v_));                                                                 \
        v_;                                                                                                            \
    })
#define WRITE_SPECIAL(name, value) __asm__ volatile("msr " #name ", %0\n isb" : : "r"(value) : "memory")

#define CCR CORTEX_REG(0xe000ed14)
#define SHPR1 CORTEX_REG(0xe000ed18)
#define SHPR2 CORTEX_REG(0xe000ed1c)
#define SHCSR CORTEX_REG(0xe000ed24)
#define CFSR CORTEX_REG(0xe000ed28)
#define HFSR CORTEX_REG(0xe000ed2c)

static uint32_t area[96] __attribute__((aligned(8)));
#define LIMIT ((uint32_t)(uintptr_t)(area + 32))

/* What the program goes on with after an exception that found no room. */
static uint32_t fresh[32] __attribute__((aligned(8)));
static uint32_t renews;

__attribute__((used)) static void fault(uint32_t back) {
    letter('!');
    show(READ_SPECIAL(ipsr));
    show(back);
    show(CFSR);
    show(HFSR);
    show(READ_SPECIAL(psp) - LIMIT);
    CFSR = CFSR, HFSR = HFSR;
    if (renews) {
        renews = 0;
        WRITE_SPECIAL(psplim, 0);
        WRITE_SPECIAL(psp, (uint32_t)(uintptr_t)fresh);
        return;
    }
    uint32_t *frame = (uint32_t *)(uintptr_t)READ_SPECIAL(psp);
    const uint16_t *at = (const uint16_t *)(uintptr_t)frame[6];
    show(*at);
    frame[6] += *at >> 11 >= 0x1d ? 4 : 2;
    frame[7] &= ~0x0600fc00u;
}
__attribute__((naked)) void UsageFault_Handler(void) {
    __asm__ volatile("mov r0, lr\n b fault");
}
__attribute__((naked)) void HardFault_Handler(void) {
    __asm__ volatile("mov r0, lr\n b fault");
}
__attribute__((used)) static void called(uint32_t back) {
    letter('*');
    show(back);
    show(READ_SPECIAL(psp) - LIMIT);
}
__attribute__((naked)) void SVC_Handler(void) {
    __asm__ volatile("mov r0, lr\n b called");
}

/* Runs one instruction with sp at this distance from the limit and a little more, enough for the frame of the
 * fault, and says where sp is after it and what of the memory there has changed. */
#define TRY(distance, text)                                                                                            \
    for (uint32_t above = distance; above <= distance + 32; above += 8) {                                              \
        for (uint32_t i = 0; i < 96; i++)                                                                              \
            area[i] = i;                                                                                               \
        letter('\n');                                                                                                  \
        show(above);                                                                                                   \
        WRITE_SPECIAL(control, 2);                                                                                     \
        uint32_t after, was;                                                                                           \
        __asm__ volatile("mov %1, sp\n mov r4, #0x44\n mov r5, #0x55\n mov r8, #0x66\n mov r9, #56\n"                  \
                         " mov r3, %3\n sub r2, r3, #60\n mov sp, r3\n msr psplim, %2\n isb\n cmp r9, #56\n " text     \
                         "\n mov r3, #0\n msr psplim, r3\n isb\n mov %0, sp\n mov sp, %1"                              \
                         : "=&r"(after), "=&r"(was)                                                                    \
                         : "r"(LIMIT), "r"(LIMIT + above)                                                              \
                         : "r2", "r3", "r4", "r5", "r8", "r9", "cc", "memory");                                        \
        show(after - LIMIT);                                                                                           \
        uint32_t sum = 0;                                                                                              \
        for (uint32_t i = 32; i < 96; i++)                                                                             \
            sum = sum * 31 + area[i];                                                                                  \
        show(sum);                                                                                                     \
    }

/* A call for which the frame does not fit, or does. */
__attribute__((naked, noinline)) static void call(uint32_t sp, uint32_t limit) {
    __asm__ volatile("push {r4, lr}\n mov r4, sp\n mov sp, r0\n msr psplim, r1\n isb\n svc 1\n"
                     " .globl later\nlater:\n movs r0, #0\n msr psplim, r0\n isb\n mov sp, r4\n pop {r4, pc}");
}
extern const char later[];
static void without_room(uint32_t above) {
    letter('\n');
    show(above);
    uint32_t sp;
    __asm__ volatile("mov %0, sp" : "=r"(sp));
    renews = above < 32;
    fresh[6] = (uint32_t)(uintptr_t)later & ~1u, fresh[7] = 1u << 24;
    call(LIMIT + above, LIMIT);
}

__attribute__((used)) static void all(void) {
    WRITE_SPECIAL(psplim, 0x20001237);
    show(READ_SPECIAL(psplim));
    WRITE_SPECIAL(psplim, 0);
    WRITE_SPECIAL(msplim, 0x38000105);
    show(READ_SPECIAL(msplim));
    TRY(40, "push {r0-r7}")
    TRY(40, "push.w {r0-r12, lr}")
    TRY(40, "sub sp, #56")
    TRY(40, "sub.w sp, sp, r9")
    /* The flags are what the subtraction gives already: QEMU 8.2 writes them before it looks at the limit. */
    TRY(40, "cmp r9, #55\n subs.w sp, sp, #52")
    TRY(40, "add.w sp, sp, #-60")
    TRY(40, "add sp, #56")
    TRY(40, "mov sp, r2")
    TRY(40, "str r4, [sp, #-52]!")
    TRY(40, "strd r4, r5, [sp, #-56]!")
    TRY(40, "ldr r8, [sp, #-60]!")
    TRY(40, "ldrd r4, r5, [sp, #-64]!")
    TRY(40, "stmdb sp!, {r0-r12, lr}")
    TRY(40, "str r4, [sp, #-60]")
    TRY(40, "pop.w {r5, r8}")
    TRY(40, "it ne\n subne sp, #56")
    TRY(40, "ite eq\n subeq sp, #56\n movne r4, r5")
    TRY(112, "vmov s0, r4\n vmov s1, r5\n vmov s15, r9\n vmov s31, r8\n vpush {s0-s31}")
    TRY(112, "vldr s0, [sp]\n vpush {d0-d15}")
    /* With the unit in use the frame is longer, and without it is not. */
    for (int used = 0; used < 2; used++)
        for (uint32_t order = 0; order < 3; order++) {
            SHPR1 = (order == 1 ? 0x80u : 0x40u) << 16;
            SHPR2 = (order == 2 ? 0x80u : 0x40u) << 24;
            WRITE_SPECIAL(control, 2 | (used ? 4 : 0));
            for (uint32_t above = 0; above <= 40; above += 8)
                if (!used || above < 32)
                    without_room(above);
        }
    letter('\n');
    /* Without a handler of its own it is a HardFault. */
    SHCSR = 0;
    TRY(40, "sub sp, #56")
    letter('\n');
    uint32_t file = debugger(1, (const uint32_t[]){(uint32_t)(uintptr_t) ":tt", 4, 3});
    debugger(5, (const uint32_t[]){file, (uint32_t)(uintptr_t)report, length});
    debugger(0x18, (const void *)0x20026);
}

int main(void) {
    static uint32_t own[1024] __attribute__((aligned(8)));
    SHCSR |= 7 << 16;
    __asm__ volatile("msr psp, %0\n movs r0, #2\n msr control, r0\n isb\n bl all" : : "r"(own + 1024) : "r0", "memory");
    return 0;
}
