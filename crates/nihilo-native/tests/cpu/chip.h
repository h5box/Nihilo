/* chip.h - a small made-up microcontroller, enough to try out translated code:
 * traps and interrupts in machine mode, a timer, a line from outside, and a few
 * registers. Without a trap handler, `ecall` is a system call of Linux. */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cpu.h"

#define FLASH_BASE 0x00010000u
#define FLASH_SIZE 0x10000u
#define RAM_BASE 0x20000000u
#define RAM_SIZE 0x8000u

enum {
    REG_OUT = 0x40000000,     /* w: a byte for the console */
    REG_NOW = 0x40000004,     /* r: nanoseconds */
    REG_SCRATCH = 0x40000008, /* rw: keeps what is written, in any size */
    REG_READY = 0x4000000c,   /* w: be ready in so many ns; r: 1 when that is over */
    REG_TIMER = 0x40000010,   /* w: interrupt every so many ns, 0 for never */
    REG_ACK = 0x40000014,     /* w: 1 for the timer, 2 for the line; r: what is pending */
    REG_SPEED = 0x40000018,   /* w: bits 0-7 divide the clock, 8-15 wait states */
    REG_RESET = 0x4000001c,   /* w: start again */
};

typedef struct chip {
    nh_cpu cpu;
    uint32_t mstatus, mie, mtvec, mscratch, mepc, mcause, mtval;
    uint32_t scratch, pending, timer_ns, starts;
    bool reset, finished;
    int32_t code; /* given to exit() */
    nh_time tick, ready;
    _Alignas(8) uint8_t ram[RAM_SIZE];
} chip;

/* From runner.c: one line for whatever leaves the core. */
void trace(nh_part *p, const char *what, uint32_t a, uint32_t b, uint32_t c);
void say(nh_part *p, const uint8_t *bytes, uint32_t n);

extern const nh_model test_chip;
/* The line from outside. */
void chip_line(nh_part *p, chip *s);

#endif
