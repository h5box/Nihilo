/* chip.h - a made-up microcontroller with a core by Arm, for tests/cpu/runner.c: memory, the core of
 * nh_cortex.h, and a debugger that takes the output (Arm's semihosting). */
#ifndef CHIP_H
#define CHIP_H

#include "nh_cortex.h"

/* FLASH_BASE, FLASH_SIZE, RAM_BASE, RAM_SIZE and KIND come with the compiler flags. */

typedef struct chip {
    union {
        nh_cpu cpu;
        nh_cortex core;
    };
    bool finished;
    int32_t code;
    _Alignas(8) uint8_t ram[RAM_SIZE];
} chip;

/* From runner.c: wait states after a reset, and one line for whatever leaves the
 * core. */
extern uint32_t chip_wait;
void trace(nh_part *p, const char *what, uint32_t a, uint32_t b, uint32_t c);
void trace_registers(nh_part *p, const nh_cpu *c);
void say(nh_part *p, const uint8_t *bytes, uint32_t n);
void noticed(nh_part *p);

extern const nh_model test_chip;
/* The line from outside: interrupt 5, for a moment. */
void chip_line(nh_part *p, chip *s);

#endif
