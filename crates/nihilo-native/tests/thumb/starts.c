/* starts.c - a program that finds out whether cortex.c, cortex.ld and arm.c have done their work. It
 * talks through the debugger that QEMU plays. */
#include "cortex.h"
#include "numbers.h"

static uint32_t debugger(uint32_t what, const void *arg) {
    register uint32_t r0 __asm__("r0") = what;
    register const void *r1 __asm__("r1") = arg;
    __asm__ volatile("bkpt 0xab" : "+r"(r0) : "r"(r1) : "memory");
    return r0;
}
/* A line at a time to the standard output: anything else takes QEMU milliseconds for each letter. */
void put(const char *text) {
    static char line[1024];
    static uint32_t length, file;
    for (; *text; text++) {
        line[length++] = *text;
        if (*text == '\n' || length == sizeof line) {
            if (!file)
                file = debugger(1, (const uint32_t[]){(uint32_t)(uintptr_t) ":tt", 4, 3});
            debugger(5, (const uint32_t[]){file, (uint32_t)(uintptr_t)line, length});
            length = 0;
        }
    }
}
static void leave(void) {
    debugger(0x18, (const void *)0x20026);
}

static volatile uint32_t ticks, calls, first, last;
void SysTick_Handler(void) {
    ticks++;
}
void SVC_Handler(void) {
    calls += 1;
}
void PendSV_Handler(void) {
    calls += 0x100;
}
void First_IRQHandler(void) {
    first++;
    cortex_irq_pend(31);
}
void Last_IRQHandler(void) {
    last++;
}

/* From outside, at any moment: whatever it interrupts must not notice. */
static volatile float outside = 1;
void Line_IRQHandler(void) {
    outside = outside * 1.5f + 0.25f;
}

static uint32_t begun = 0x11223344;
static uint32_t nothing[4];
CORTEX_FAST_DATA static uint32_t quick[3] = {1, 2, 3};
CORTEX_IN_RAM static uint32_t here(uint32_t v) {
    uint32_t pc;
    __asm__ volatile("mov %0, pc" : "=r"(pc));
    return pc + v * 0;
}
CORTEX_FAST_CODE static uint32_t near(uint32_t v) {
    uint32_t pc;
    __asm__ volatile("mov %0, pc" : "=r"(pc));
    return pc + v * 0;
}
struct big {
    uint32_t word[20];
};
static volatile struct big one = {{1, 2, 3}}, other;

static uint32_t started __attribute__((section(".noinit")));
void HardFault_Handler(void) {
    put("fault\n");
    cortex_reset();
}

static void line(const char *name, uint32_t value) {
    put(name);
    hex(value);
    put("\n");
}

int main(void) {
    if (started == 0x600d600d) {
        put("again\n");
        leave();
    }
    line("data ", begun);
    line("bss ", nothing[0] | nothing[3] | other.word[2]);
    line("fast ", quick[0] + quick[1] + quick[2]);
    line("quick at ", (uint32_t)(uintptr_t)quick >> 12);
    line("here ", here(0) >> 12);
    line("near ", near(0) >> 12);
    other = one;
    line("copy ", other.word[2] + other.word[19]);
    line("stack ", (uint32_t)(uintptr_t)_estack);

    cortex_irq_priority(0, 0x40);
    cortex_irq_priority(31, 0x80);
    cortex_irq_enable(0);
    cortex_irq_enable(31);
    cortex_irq_enable(5);
    uint32_t was = cortex_lock();
    cortex_irq_pend(0);
    cortex_sync();
    line("locked ", first);
    cortex_unlock(was);
    cortex_sync();
    line("first ", first);
    line("last ", last);
    __asm__ volatile("svc 3");
    CORTEX_ICSR = 1u << 28;
    cortex_sync();
    line("calls ", calls);
    CORTEX_SYST_RVR = 9999;
    CORTEX_SYST_CVR = 0;
    CORTEX_SYST_CSR = 7;
    while (ticks < 3)
        cortex_sleep();
    CORTEX_SYST_CSR = 0;
    put("ticks\n");

    all_numbers();
    started = 0x600d600d;
    /* No instruction: HardFault, which starts everything anew. */
    __asm__ volatile("udf 0");
    for (;;) {
    }
}
