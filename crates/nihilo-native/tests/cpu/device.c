/* Firmware as people write it for small chips: it waits for a flag, sleeps until
 * an interrupt, changes its clock, runs code from RAM and starts itself again.
 * Each line it prints is a word and numbers. */
#include "chip_registers.h"
#include "firmware.h"

void traps_on(void);
void traps_off(void);
extern volatile uint32_t ticks;
/* The word behind .bss, which start-up code leaves alone. */
extern volatile uint32_t _ebss[];

static void text(const char *s) {
    while (*s)
        CHIP(REG_OUT) = (uint8_t)*s++;
}
static void number(uint32_t v) {
    char digits[11];
    int n = sizeof digits;
    digits[--n] = 0;
    do
        digits[--n] = (char)('0' + v % 10);
    while (v /= 10);
    text(" ");
    text(digits + n);
}

/* `rounds` times two instructions of 4 bytes, the second one a jump back. */
__attribute__((naked, noinline, aligned(4))) static void spin(uint32_t rounds __attribute__((unused))) {
    __asm__(".option push\n.option norvc\n"
            "1: addi a0, a0, -1\n"
            "bnez a0, 1b\n"
            "ret\n.option pop\n");
}
typedef void wait(uint32_t rounds);
/* Not inline, so that the same instructions stand around each measurement. */
__attribute__((noinline)) static uint32_t duration(wait *w, uint32_t rounds) {
    uint32_t start = CHIP(REG_NOW);
    w(rounds);
    return CHIP(REG_NOW) - start;
}
/* What 32 rounds take, without what goes on around them. */
static uint32_t rounds32(wait *w) {
    return duration(w, 40) - duration(w, 8);
}

static void clocks(void) {
    for (uint32_t divide = 1; divide <= 3; divide++) {
        for (uint32_t wait = 0; wait <= 3; wait++) {
            CHIP(REG_SPEED) = wait << 8 | divide;
            uint32_t took = rounds32(spin);
            CHIP(REG_SPEED) = 1 << 8 | 1;
            text("clock");
            number(divide);
            number(wait);
            number(took);
            text("\n");
        }
    }
}

static void ram_code(void) {
    static uint32_t copy[3];
    memcpy(copy, (const void *)spin, sizeof copy);
    __asm__ volatile("fence.i");
    wait *w = (wait *)(uintptr_t)copy;
    uint32_t before = rounds32(w);
    /* addi a0, a0, -2 */
    copy[0] = 0xffe50513;
    __asm__ volatile("fence.i");
    text("ram");
    number(before);
    number(rounds32(w));
    text("\n");
}

static void polling(void) {
    uint32_t n = 0;
    CHIP(REG_READY) = 5000;
    while (!CHIP(REG_READY))
        n++;
    text("polled");
    number(n);
    text("\n");
}

static void sleeping(void) {
    traps_on();
    uint32_t start = CHIP(REG_NOW);
    while (ticks < 12) {
        /* An interrupt between the question and wfi must not be slept through. The
         * two instructions are one piece, so that the test knows their distance. */
        __asm__ volatile("csrci mstatus, 8");
        if (ticks < 12)
            __asm__ volatile("wfi\n"
                             "csrsi mstatus, 8");
        else
            __asm__ volatile("csrsi mstatus, 8");
    }
    text("slept");
    number(CHIP(REG_NOW) - start);
    text("\n");
    __asm__ volatile("csrci mstatus, 8");
    CHIP(REG_TIMER) = 0;
}

int main(void) {
    uint32_t starts = CHIP(REG_RESET);
    text("start");
    number(starts);
    text("\n");
    if (starts == 1) {
        clocks();
        ram_code();
        polling();
        sleeping();
        *_ebss = 0x600d;
        CHIP(REG_RESET) = 1;
        for (;;)
            ;
    }
    text("kept");
    number(*_ebss);
    number(ticks);
    text("\n");
    return *_ebss == 0x600d ? 42 : 1;
}
