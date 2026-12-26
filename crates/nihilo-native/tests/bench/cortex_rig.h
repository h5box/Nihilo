/* cortex_rig.h - a microcontroller with a Cortex-M on the bench together with its core, but without
 * instructions.
 *
 * The test plays the program: it reads and writes registers with get() and set(), which take no
 * time, and leaves handlers with leave(). Interrupts are taken as the core takes them. There is one
 * chip at a time. A fault that a test does not expect ends the program, so everything the program
 * does wrong in the eyes of the model is found.
 *
 * The rig.h of a chip defines, before it includes this one: RIG_FLASH and RIG_FLASH_BYTES, where its
 * flash is, RIG_VECTORS, how many entries its table of vectors has, and RIG_STACK, what stands in the
 * first. CHIP names its model. If a second stage starts the program, RIG_TABLE says where in the flash the vectors
 * are, RIG_ENTRY where that stage begins, and RIG_BOOTS() plays it.
 */
#ifndef CORTEX_RIG_H
#define CORTEX_RIG_H

#include "bench.h"
#include "nh_cortex.h"

#ifndef RIG_ENTRY
#define RIG_TABLE 0
#define RIG_ENTRY RIG_START
#define RIG_BOOTS() ((void)0)
#endif
#define RIG_START (RIG_FLASH + 0x200)

#define JOINED_(a, b) a##b
#define JOINED(a, b) JOINED_(a, b)
/* The chip under test */
extern const nh_model CHIP;
#define DECLARED(chip) NH_SOC_DECLARE(chip)
DECLARED(CHIP);
extern bench *b;

/* Of each chip: supplies, stimuli, and what its flash holds besides the vectors */
void rig_surrounds(uint8_t *flash);

/* A new chip with its supplies, off, and its reset pin left alone. */
void rig_new(void);
/* The same, switched on, and the core has just started. */
void rig_start(void);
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

/* Interrupts, by their number in the vector table of the chip */
void enable(int irq);
void priority(int irq, int priority);
/* The interrupt whose handler the core has entered; other exceptions count from -15 to -1, SysTick. */
enum { NO_HANDLER = -16 };
int entered(void);
/* The handler returns. */
void leave(void);

/* The supply fails, and comes back: the flash keeps what it has. */
void rig_off(void);
void rig_on(void);
/* The core has just started again, after any other reset: goes as far as the first instruction of the program. */
void rig_restarted(void);

/* The core as the model sees it, and its clock. */
nh_cortex *core(void);
double rig_hertz(void);
/* How long it took to go on the last time it did */
nh_time rig_late(void);
int rig_wait(void);
int rig_fill(void); /* see nh_core_cache() */
bool rig_runs(void);
/* The core stands still until then, for it needs the flash: see nh_flash_waits(). */
nh_time rig_stalled(void);
int rig_wakes(void);

/* Outside: something happens at a moment; somebody watches all pins; wires that depend on others. */
void at(nh_time t, void (*f)(void *), void *arg);
void watch(void (*w)(int pin, bool high));
/* w() whenever something has happened, for wires that do not follow at once */
void rig_wires(void (*w)(void));

/* One more fault than before, which contains `text`; or none. */
void expect_fault(const char *text);
void no_fault(void);

/* TEST(name) { ... } is one case, RUN(name) executes it; the program ends with `return verdict();`. */
#define TEST(name) static void name(void)
#define RUN(name) (test(#name), name(), rig_end())
void test(const char *name);
int verdict(void);

uint32_t random_below(uint32_t *seed, uint32_t n);

#endif
