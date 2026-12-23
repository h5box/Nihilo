/* rig.h - a CH32V003 on the bench together with its core.
 *
 * Either the test itself plays the program: it reads and writes registers with
 * get() and set(), which take no time. Or an interpreter executes firmware, in
 * the order and with the costs that nh_cpu.h prescribes. There is one chip at a
 * time. A fault that a test does not expect ends the program, so everything the
 * firmware does wrong in the eyes of the model is found.
 */
#ifndef RIG_H
#define RIG_H

#include "bench.h"
#include "nh_cpu.h"
#include "regs.h"

extern const nh_model ch32v003;
NH_SOC_DECLARE(ch32v003);
extern bench *b;

/* A new chip with 3.3 V at VDD, off. `elf` is NULL if the test plays the program,
 * and BLANK for a chip that nobody has programmed. */
#define BLANK ((const char *)-1)
void rig_new(const char *elf);
/* The same, switched on, and the core has just started. */
void rig_start(const char *elf);
/* Ends the test: nothing may have been complained about. */
void rig_end(void);

void run_for(nh_time t);
void run_to(nh_time t);
/* Runs until `done` returns true; at most `limit`. */
bool run_until(bool (*done)(void), nh_time limit);
/* Lets the core be late by up to a block, as translated code may be. */
void rig_lag(bool on);

/* What the program does, at the present moment. */
uint32_t get(uint32_t addr);
uint32_t get16(uint32_t addr);
uint32_t get8(uint32_t addr);
void set(uint32_t addr, uint32_t value);
void set16(uint32_t addr, uint32_t value);
void set8(uint32_t addr, uint32_t value);
uint32_t csr(int number);
void set_csr(int number, uint32_t value);
void play(nh_cpu_event event, uint32_t arg);
void wfi(void);
void mret(void);

/* A program with interrupts for the test to play: mtvec points to a table in
 * RAM, interrupts are on, pc is 0x100. */
void rig_play(uint32_t intsyscr);
void enable(int vector);
void pend(int vector);
/* The vector whose handler the core has just entered, or -1. */
int entered(void);

/* The core as the model sees it. */
nh_cpu *cpu(void);
/* Hertz and wait states that the runtime has been told; when the core goes on
 * after the last nh_core_resume(). */
double rig_hertz(void);
int rig_wait(void);
nh_time rig_resumes(void);

/* The last fault contains `text`. Forgets all faults so far. */
void fault(const char *text);
void no_fault(void);
int rig_wakes(void); /* number of wake-ups of the model so far */

/* The outside: f(arg) at time t, and w(pin, high) for every change of a level. */
void at(nh_time t, void (*f)(void *), void *arg);
void watch(void (*w)(int pin, bool high));
/* w() after everything the chip has done, for wires that do not follow at once. */
void rig_wires(void (*w)(void));
/* Changes of one pin. The n-th since time `from`; NH_NEVER if there is none. */
nh_time edge_of(int pin, bool high, nh_time from, int n);
int edges_of(int pin, nh_time from, nh_time to);

/* Variables of the firmware. */
uint32_t symbol(const char *name);
uint32_t word_at(uint32_t addr);
uint32_t word_of(const char *name, int index);
int stack_used(void);
uint64_t instructions(void); /* executed so far */

/* A number from 0 to n - 1; the sequence depends on nothing but the seed. */
uint32_t random_below(uint32_t *seed, uint32_t n);

/* Checks a time in picoseconds. */
#define CHECK_TIME(value, want, error) CHECK_NEAR((double)(value) / 1e6, (double)(want) / 1e6, (double)(error) / 1e6)

#define TEST(name) static void name(void)
#define RUN(name) (rig_name(#name), name(), rig_end())
void rig_name(const char *name);

#endif
