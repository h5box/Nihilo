/* rig.h - an STM32 on the bench together with its core, but without instructions.
 *
 * The test plays the program: it reads and writes registers with get() and set(), which take no
 * time, and leaves handlers with leave(). Interrupts are taken as the core takes them. There is one
 * chip at a time. A fault that a test does not expect ends the program, so everything the program
 * does wrong in the eyes of the model is found.
 */
#ifndef RIG_H
#define RIG_H

#include "bench.h"
#include "nh_cortex.h"
#include "regs.h"

/* BIG: the chip has what those of category 3 have, RM 1.5. */
#ifdef BIG
#define PIN_VDD PIN_VDD_16
#elif !defined STM32G031
#define PIN_VDD PIN_VDD_24
#endif

#define JOINED_(a, b) a##b
#define JOINED(a, b) JOINED_(a, b)
/* The chip under test, such as stm32g431 */
extern const nh_model CHIP;
#define DECLARED(chip) NH_SOC_DECLARE(chip)
DECLARED(CHIP);
extern bench *b;

/* A new chip with 3.3 V at its supplies, off, with NRST left alone. */
void rig_new(void);
/* The same, switched on, and the core has just started. */
void rig_start(void);
/* The same with a crystal of so many Hz at the inputs of HSE */
void rig_start_with(double crystal);
/* Ends the test: nothing may have been complained about. */
void rig_end(void);

void run_for(nh_time t);
void run_to(nh_time t);
/* Runs until `done` returns true; at most `limit`. */
bool run_until(bool (*done)(void), nh_time limit);
bool wait_bits(uint32_t addr, uint32_t mask, uint32_t value, nh_time limit);

/* What the program does, at the present moment. */
uint32_t get(uint32_t addr);
uint32_t get16(uint32_t addr);
uint32_t get8(uint32_t addr);
void set(uint32_t addr, uint32_t value);
void set16(uint32_t addr, uint32_t value);
void set8(uint32_t addr, uint32_t value);
void set_bits(uint32_t addr, uint32_t bits);
void clear_bits(uint32_t addr, uint32_t bits);
void play(nh_cpu_event event, uint32_t arg);
void wfi(void);
/* CPSID i and CPSIE i */
void rig_primask(uint32_t value);
/* The RAM of the chip; from now on the state of the model does not move any more. */
uint8_t *rig_ram(void);
/* Its flash, as a programmer sees it */
uint8_t *rig_flash(void);

/* Interrupts, by their number in the vector table of the chip */
void enable(int irq);
void priority(int irq, int priority);
/* The interrupt whose handler the core has entered; other exceptions count from -15 to -1, SysTick. */
enum { NO_HANDLER = -16 };
int entered(void);
/* The handler returns. */
void leave(void);

/* The core stands still until then, for it needs the flash: see nh_flash_waits(). */
nh_time rig_stalled(void);
/* What the chip drew when it said so. In a circuit the clock of the core is ahead from that moment on: what the
 * chip changed later would happen at the end of the wait. */
double rig_stalled_amps(void);
/* The supply fails, and comes back: the flash keeps what it has. */
void rig_off(void);
void rig_on(void);
bool rig_is_on(void);

/* The core as the model sees it, and its clock. */
nh_cortex *core(void);
double rig_hertz(void);
/* How long it took to go on the last time it did */
nh_time rig_late(void);
int rig_wait(void);
/* What a line costs that the cache for instructions lacks; whether anything is in there */
int rig_fill(void);
/* The same for what the program reads, and what a read costs without that cache */
int rig_data_fill(void);
int rig_data_wait(void);
bool rig_data_cached(void);
void rig_fetches(void);
bool rig_cached(void);
bool rig_runs(void);
int rig_wakes(void);
int rig_resets(void);

/* Outside: something happens at a moment; somebody watches all pins; wires that depend on others. */
void at(nh_time t, void (*f)(void *), void *arg);
void watch(void (*w)(int pin, bool high));

/* One more fault than before, which contains `text`; or none. */
void expect_fault(const char *text);
void no_fault(void);

/* TEST(name) { ... } is one case, RUN(name) executes it; the program ends with `return verdict();`. */
#define TEST(name) static void name(void)
#define RUN(name) (test(#name), name(), rig_end())
void test(const char *name);
int verdict(void);

/* 170 MHz from HSI through the PLL in range 1 boost mode, with the clocks of all ports and SYSCFG
 * on: the steps of RM 6.1.5. An STM32G0 gets its 64 MHz. */
void rig_fast(void);

uint32_t random_below(uint32_t *seed, uint32_t n);

#endif
