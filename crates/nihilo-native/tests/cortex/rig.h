/* rig.h - a Cortex-M without instructions: the test does what a program would do.
 *
 * The chip has a vector table and RAM and otherwise only what nh_cortex.h gives it. Its clock
 * is 100 MHz, so a cycle is 10 ns. */
#ifndef RIG_H
#define RIG_H

#include "nh_cortex.h"

#define RAM 0x20000000u
#define RAM_BYTES 0x10000u
#define STACK (RAM + RAM_BYTES)
#define CODE 0x08000400u
/* Where the handler of exception n begins. */
#define HANDLER(n) (0x08001000u + 0x100u * (uint32_t)(n))
#define CYCLE 10000 /* ps */

typedef struct chip {
    nh_cortex core;
    uint8_t ram[RAM_BYTES];
} chip;

extern chip it;
extern nh_cortex_chip arm;
#define X it.core.cpu.x
#define PC it.core.cpu.pc

void start(nh_cortex_kind kind); /* power and reset; the core stands at CODE */
void vector(int n, uint32_t value);

/* The core works for so many cycles; what is due in between happens. */
void work(uint64_t cycles);
uint64_t cycle(void);
/* The cycle in which the core begins what pc shows. */
uint64_t begins(void);

uint32_t get(uint32_t addr);
void set(uint32_t addr, uint32_t value);
void set8(uint32_t addr, uint32_t value);
uint32_t ram(uint32_t addr);
void event(int event, uint32_t arg);
uint32_t csr(int csr, nh_csr_op op, uint32_t value);
void line(int irq, bool on);
/* NH_CPU_CORE with a special register and one of the core */
void core(uint32_t what, uint32_t number, uint32_t reg);
/* `bx` to somewhere without code; bit 0 is Thumb. */
void bx(uint32_t to);
/* The handler returns with `bx lr`. */
void bx_lr(void);

int faults(void);
bool said(const char *text); /* the last fault contains it; forgets it */
extern int notes;            /* calls of nh_note_once() */
extern int resets, sleeps, deep_sleeps;

#define CHECK(ok) check((ok), #ok, __LINE__)
#define EQUAL(value, want) equal((value), (want), #value, __LINE__)
void check(bool ok, const char *text, int line);
void equal(uint64_t value, uint64_t want, const char *text, int line);

#endif
