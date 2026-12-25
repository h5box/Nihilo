/* nowhere.c - exceptions whose registers cannot be saved, since there is no memory where the stack pointer shows. */
#include "cortex.h"

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}
static char report[4000];
static uint32_t length;
static void letter(char c) {
    report[length++] = c;
}
static void show(uint32_t v) {
    letter(' ');
    for (int i = 28; i >= 0; i -= 4)
        letter("0123456789abcdef"[v >> i & 15]);
}
#define SHPR1 CORTEX_REG(0xe000ed18)
#define SHPR2 CORTEX_REG(0xe000ed1c)
#define SHCSR CORTEX_REG(0xe000ed24)
#define CFSR CORTEX_REG(0xe000ed28)
#define HFSR CORTEX_REG(0xe000ed2c)
#define NOWHERE 0x70000000

static uint32_t own[256] __attribute__((aligned(8))), fresh[32] __attribute__((aligned(8)));

/* The first of the handlers puts the stack back that the exception was to use. */
__attribute__((used)) static void handle(uint32_t back) {
    uint32_t who, psp;
    __asm__ volatile("mrs %0, ipsr\n mrs %1, psp" : "=r"(who), "=r"(psp));
    show(who);
    show(back);
    show(psp);
    show(CFSR);
    show(HFSR);
    CFSR = CFSR, HFSR = HFSR;
    __asm__ volatile("msr psp, %0\n isb" : : "r"(fresh));
}
#define ENTRY(name)                                                                                                    \
    __attribute__((naked)) void name(void) {                                                                           \
        __asm__ volatile("mov r0, lr\n b handle");                                                                     \
    }
ENTRY(HardFault_Handler)
ENTRY(BusFault_Handler)
ENTRY(SVC_Handler)

__attribute__((naked, noinline)) static void call(uint32_t sp) {
    __asm__ volatile("push {r4, lr}\n mov r4, sp\n mov sp, r0\n svc 1\n .globl later\nlater:\n"
                     " mov sp, r4\n pop {r4, pc}");
}
extern const char later[];

__attribute__((used)) static void all(void) {
    for (int enabled = 0; enabled < 2; enabled++)
        for (int order = 0; order < 3; order++) {
            SHCSR = (uint32_t)enabled << 17;
            SHPR1 = (order == 1 ? 0x80u : 0x40u) << 8;
            SHPR2 = (order == 2 ? 0x80u : 0x40u) << 24;
            fresh[6] = (uint32_t)(uintptr_t)later & ~1u, fresh[7] = 1u << 24;
            call(NOWHERE);
            letter('\n');
        }
    uint32_t file = debugger(1, (const uint32_t[]){(uint32_t)(uintptr_t) ":tt", 4, 3});
    debugger(5, (const uint32_t[]){file, (uint32_t)(uintptr_t)report, length});
    debugger(0x18, (const void *)0x20026);
}

int main(void) {
    __asm__ volatile("msr psp, %0\n movs r0, #2\n msr control, r0\n isb\n bl all" : : "r"(own + 256) : "r0", "memory");
    return 0;
}
