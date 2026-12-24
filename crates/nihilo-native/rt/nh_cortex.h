/* nh_cortex.h - the processor core of an Arm microcontroller without its instructions.
 *
 * Interrupts, exceptions, SysTick, sleep, faults and the registers from 0xe0000000 to
 * 0xe00fffff are the same in every chip with a Cortex-M. The model of such a chip puts an
 * nh_cortex in front of its state, describes its core once in an nh_cortex_chip, and calls the
 * functions below. nh_cpu.h stays in force: this lies between the model and that.
 *
 *     typedef struct chip {
 *         nh_cortex core;                   // first
 *         uint8_t ram[RAM_BYTES];
 *         ...
 *     } chip;
 *
 *     static const nh_cortex_chip arm = {
 *         .kind = NH_CORTEX_M4F, .irqs = 102, .priority_bits = 4, .systick_divider = 8,
 *         .read = bus_read, .write = bus_write, .reset = chip_reset, .sleep = chip_sleep,
 *     };
 *
 *     uint32_t stm32_read(nh_part *p, void *state, uint32_t addr, int bytes) {
 *         chip *c = state;
 *         uint32_t value = nh_cortex_owns(addr) ? nh_cortex_read(p, &arm, state, addr, bytes)
 *                                               : bus_read(p, state, addr, bytes);
 *         plan(p, c);
 *         return value;
 *     }
 *     // stm32_write() likewise
 *     uint32_t stm32_csr(...) { value = nh_cortex_csr(p, &arm, state, csr, op, value, write); plan(p, c); .. }
 *     void stm32_event(...)   { nh_cortex_event(p, &arm, state, event, arg); plan(p, c); }
 *
 *     static void wake(nh_part *p, void *state) {
 *         // what is due in the peripherals first: it may raise lines; then
 *         nh_cortex_look(p, &arm, state);
 *         plan(p, c);
 *     }
 *
 *     // A part has one wake-up. The core is one more that waits for it.
 *     static void plan(nh_part *p, chip *c) {
 *         nh_wake_at(p, earliest of the peripherals and nh_cortex_due(&c->core));
 *     }
 *
 * Whatever is called here, nh_cortex_due() may be earlier afterwards: look at it at the end of
 * every callback and of every function that translated code calls.
 *
 * An interrupt is never taken where its line rises. The core notes it, is due at once, and
 * nh_cortex_look() takes it: in power, wake, edge (after nh_core_ready() agreed) and
 * stimulus, where the registers may be changed. nh_cortex_event() does that by itself.
 */
#ifndef NH_CORTEX_H
#define NH_CORTEX_H

#include "nh_cpu.h"

typedef enum {
    NH_CORTEX_M0PLUS, /* Armv6-M */
    NH_CORTEX_M4F,    /* Armv7E-M with single precision floating point */
} nh_cortex_kind;

/* Why the core asks for a reset of the chip. */
typedef enum {
    NH_CORTEX_SYSRESETREQ, /* firmware wrote AIRCR */
} nh_cortex_reason;

/* What is fixed in one kind of chip. All functions get the state the runtime gave the model. */
typedef struct nh_cortex_chip {
    nh_cortex_kind kind;
    int irqs;             /* interrupt lines of the NVIC, at most NH_CORTEX_IRQS */
    int priority_bits;    /* 2 on a Cortex-M0+, 4 on every STM32 with a Cortex-M4 */
    int systick_divider;  /* SysTick with CLKSOURCE 0 counts HCLK divided by this; 0: it has no such clock */
    uint32_t calibration; /* what SYST_CALIB reads */

    /* NULL, or for each line its name in the manual, for messages. */
    const char *const *irq_names;

    /* Memory as the core sees it at any address, for vectors and stack frames; peripherals are
     * wrong here. What does not exist is told by nh_cortex_refuses(). */
    uint32_t (*read)(nh_part *p, void *state, uint32_t addr, int bytes);
    void (*write)(nh_part *p, void *state, uint32_t addr, uint32_t value, int bytes);

    /* Resets the whole chip, which ends with nh_cortex_reset(). Called from nh_cortex_look() and
     * nh_cortex_event(). */
    void (*reset)(nh_part *p, void *state, nh_cortex_reason why);

    /* May be NULL. The core falls asleep (`on`), with SLEEPDEEP or without, or wakes up again.
     * What it returns when waking is the time until the core runs. In deep sleep the chip stops
     * and starts the clock with nh_cortex_clock(). */
    nh_time (*sleep)(nh_part *p, void *state, bool on, bool deep);
} nh_cortex_chip;

#define NH_CORTEX_IRQS 240

/* Numbers of exceptions; line n of the NVIC is exception 16 + n. */
enum {
    NH_CORTEX_RESET = 1,
    NH_CORTEX_NMI = 2,
    NH_CORTEX_HARDFAULT = 3,
    NH_CORTEX_MEMMANAGE = 4,
    NH_CORTEX_BUSFAULT = 5,
    NH_CORTEX_USAGEFAULT = 6,
    NH_CORTEX_SVCALL = 11,
    NH_CORTEX_DEBUGMON = 12,
    NH_CORTEX_PENDSV = 14,
    NH_CORTEX_SYSTICK = 15,
    NH_CORTEX_IRQ0 = 16,
    NH_CORTEX_EXCEPTIONS = NH_CORTEX_IRQ0 + NH_CORTEX_IRQS,
};
#define NH_CORTEX_WORDS (NH_CORTEX_EXCEPTIONS / 32)

/* A model reads what it wants, but writes only `cpu` and only where nh_cpu.h allows it. */
typedef struct nh_cortex {
    nh_cpu cpu; /* x[0] to x[12], x[13] = SP in use, x[14] = LR; pc without bit 0.
                   x[0] is an ordinary register here */

    /* Up to date where cpu.x[] is. Translated code holds them in variables meanwhile. */
    uint32_t apsr;     /* N Z C V Q in bits 31 to 27, GE in 19 to 16, all others 0 */
    uint32_t s[32];    /* S0 to S31 as bits */
    uint32_t fpscr;    /* with its flags in 31 to 28 */
    uint32_t fp_ready; /* An instruction for floating point may run. Otherwise the translated
                          code raises NH_CORTEX_FLOAT in front of it and looks again. */

    uint32_t banked_sp; /* the stack pointer not in use */
    uint32_t ipsr;      /* exception being handled, 0 in thread mode */
    uint32_t primask, faultmask, basepri, control;

    /* Bit n is exception n */
    uint32_t enabled[NH_CORTEX_WORDS], pending[NH_CORTEX_WORDS], active[NH_CORTEX_WORDS], line[NH_CORTEX_WORDS];
    uint8_t priority[NH_CORTEX_EXCEPTIONS];

    uint32_t vtor, prigroup, scr, ccr, shcsr, cfsr, hfsr, mmfar, bfar, actlr;
    uint32_t cpacr, fpccr, fpcar, fpdscr;
    uint32_t demcr, dwt_ctrl;

    /* Time in cycles of HCLK, see nh_cortex_cycle() */
    uint64_t period_fs, clock_cycle;
    nh_time clock_time;

    uint32_t cyccnt_runs, cyccnt_held; /* DWT_CYCCNT stands during sleep, too */
    uint64_t cyccnt_base;              /* cycle in which it was 0 */
    uint32_t tick_ctrl, tick_load;     /* SYST_CSR without COUNTFLAG, SYST_RVR */
    uint32_t tick_flag;                /* COUNTFLAG */
    uint32_t tick_held;                /* the counter while it stands */
    uint32_t tick_top;                 /* what it began with when it was last at 0 */
    uint64_t tick_was, tick_zero;      /* cycle in which it got to 0 last, and will next */

    uint32_t sleeping;     /* 0, 1 after WFI, 2 after WFE */
    uint32_t event;        /* the event register of WFE */
    uint32_t locked;       /* lockup: only a reset helps */
    uint32_t reset_wanted; /* 1 + nh_cortex_reason */
    uint32_t refused;      /* a fault to come: its bits of CFSR, or bit 31 for a vector */
    uint32_t looks;        /* nh_cortex_look() has something to do */
    uint32_t entering;     /* exception whose handler begins in the cycle entry_end, 0 for none */
    uint64_t entry_end;
} nh_cortex;

/* ------------------------------------------------- for the model of a chip */

/* In power(), when the supply comes: like nh_cortex_reset(), and also what only a loss of supply
 * resets. The state is zeroed. nh_cortex_clock() has to be called before. */
void nh_cortex_power(nh_part *p, const nh_cortex_chip *k, void *state, nh_time delay);

/* At the end of a reset of the chip, once its memory map stands as after a reset. Clears the
 * core, takes SP and PC from the vector table at address 0 and starts `delay` after now. */
void nh_cortex_reset(nh_part *p, const nh_cortex_chip *k, void *state, nh_time delay);

/* Instead of nh_core_clock(): the length of a cycle of HCLK, 0 while it stands still, and the
 * wait states of the flash. */
void nh_cortex_clock(nh_part *p, void *state, uint64_t period_fs, uint32_t wait);

/* Cycles of HCLK since power-up, at nh_now(), and the moment at which one begins. For
 * everything on the chip that counts HCLK. */
uint64_t nh_cortex_cycle(nh_part *p, const void *state);
nh_time nh_cortex_time(const void *state, uint64_t cycle);

/* The request of a peripheral, as a level: call it when it changes; the same level twice does
 * nothing. The interrupt gets pending when it rises, and again after its handler if the line is
 * still high then. A line that falls does not take back what is pending. */
void nh_cortex_line(nh_part *p, const nh_cortex_chip *k, void *state, int irq, bool on);
/* A request that is a pulse of one cycle. */
void nh_cortex_pulse(nh_part *p, const nh_cortex_chip *k, void *state, int irq);
void nh_cortex_nmi(nh_part *p, const nh_cortex_chip *k, void *state);
/* An event for WFE from outside of the core, such as a line of EXTI in event mode. */
void nh_cortex_wakes(nh_part *p, const nh_cortex_chip *k, void *state);

/* The access under way goes to nothing: the core gets a bus error. Say first with nh_fault()
 * what the firmware did wrong. The core takes it after the instruction, unlike a real one, which
 * stands at a load that fails: BFAR is right then, the saved pc is a few instructions late. */
void nh_cortex_refuses(nh_part *p, void *state, uint32_t addr, bool write);

/* When nh_cortex_look() wants to be called, NH_NEVER for not at all; and that call. */
nh_time nh_cortex_due(const void *state);
void nh_cortex_look(nh_part *p, const nh_cortex_chip *k, void *state);

/* Whether the core itself answers at this address, and its registers. */
static inline bool nh_cortex_owns(uint32_t addr) {
    return addr >> 20 == 0xe00;
}
uint32_t nh_cortex_read(nh_part *p, const nh_cortex_chip *k, void *state, uint32_t addr, int bytes);
void nh_cortex_write(nh_part *p, const nh_cortex_chip *k, void *state, uint32_t addr, uint32_t value, int bytes);

/* <soc>_csr and <soc>_event pass everything on to these. */
uint32_t nh_cortex_csr(nh_part *p, const nh_cortex_chip *k, void *state, int csr, nh_csr_op op, uint32_t value,
                       bool write);
void nh_cortex_event(nh_part *p, const nh_cortex_chip *k, void *state, nh_cpu_event event, uint32_t arg);

/* ------------------------------------------------- for the translated code */

/* What _csr knows, by the number SYSm of MRS and MSR. CPS sets and clears bit 0 of the first two.
 * An interrupt that this lets through comes at the next place where a run may stop; ISB is one. */
enum {
    NH_CORTEX_PRIMASK = 16,
    NH_CORTEX_BASEPRI = 17,
    NH_CORTEX_BASEPRI_MAX = 18,
    NH_CORTEX_FAULTMASK = 19,
};

/* What _event knows beside the events of nh_cpu.h. pc points behind the instruction for those
 * marked with +, at it for the others. Of nh_cpu.h, ILLEGAL, EBREAK (BKPT), WFI and BAD_FETCH
 * are used; an exception returns by BAD_FETCH at an address from 0xf0000000 on. */
enum {
    NH_CORTEX_SVC = 64,  /* + arg: its number */
    NH_CORTEX_WFE,       /* + */
    NH_CORTEX_SEV,       /* + */
    NH_CORTEX_MRS,       /* + arg: SYSm | register << 8, for all but the four above */
    NH_CORTEX_MSR,       /* + arg: SYSm | register << 8 | mask (bits 11 and 10 of the word) << 16 */
    NH_CORTEX_FLOAT,     /* floating point while fp_ready is 0; runs the instruction afterwards */
    NH_CORTEX_UNALIGNED, /* arg: the address */
    NH_CORTEX_DIVIDE,    /* by zero with CCR.DIV_0_TRP set */
    NH_CORTEX_ARM_STATE, /* jump to an address with bit 0 clear, which is in arg; pc as after it */
};

#endif
