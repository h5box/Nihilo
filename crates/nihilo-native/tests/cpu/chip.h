/* chip.h - a small made-up microcontroller, enough to try out translated code:
 * traps and interrupts in machine mode, a timer, a line from outside, and a few
 * registers. Without a trap handler, `ecall` is a system call of Linux. */
#ifndef CHIP_H
#define CHIP_H

#include "chip_registers.h"
#include "nh_cpu.h"
#include "nh_flash.h"

/* 1 if the core is one by Arm, of which this chip has only the instructions: neither its interrupts nor
 * its registers. */
#ifndef ARM
#define ARM 0
#endif

/* FLASH_BASE, FLASH_SIZE, RAM_BASE and RAM_SIZE come with the compiler flags, CACHE_LINES if there is a
 * cache, DATA_LINES if there is another for data, and PAGES if firmware may change some of the flash. */

typedef struct chip {
    nh_cpu cpu;
#ifdef PAGES
    nh_page pages[PAGES]; /* a reset leaves them alone */
#endif
    uint32_t mstatus, mie, mtvec, mscratch, mepc, mcause, mtval;
    uint32_t scratch, pending, timer_ns, starts;
    bool reset, finished;
    int32_t code; /* given to exit() */
    nh_time tick, ready;
    /* The counter had `count` at `since`. */
    uint32_t count, pace;
    nh_time since;
    uint64_t period_fs;
    nh_time flag; /* when it becomes 1 */
    /* Under way to the flash. */
    struct written {
        nh_time done; /* 0 if nothing is */
        uint32_t address, value;
        int bytes;
    } written;
    uint16_t level;
    bool shut;
#ifdef CACHE_LINES
    NH_CACHE(CACHE_LINES) cache;
#endif
#ifdef DATA_LINES
    NH_CACHE(DATA_LINES) data_cache;
#endif
    _Alignas(8) uint8_t ram[RAM_SIZE];
} chip;

/* From runner.c: wait states after a reset, cycles for a line of the cache, and one line for whatever leaves the
 * core. */
extern uint32_t chip_wait, chip_fill;
void trace(nh_part *p, const char *what, uint32_t a, uint32_t b, uint32_t c);
void trace_registers(nh_part *p, const nh_cpu *c);
void say(nh_part *p, const uint8_t *bytes, uint32_t n);
/* Something is due for others now. */
void disturb(nh_part *p);
/* The core does something of which others may hear: it is not to have promised otherwise. */
void noticed(nh_part *p);

extern const nh_model test_chip;
/* The line from outside. */
void chip_line(nh_part *p, chip *s);

#endif
