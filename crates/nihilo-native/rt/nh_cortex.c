/* nh_cortex.c - see nh_cortex.h. The sections are those of the Armv7-M Architecture Reference
 * Manual (ARM DDI 0403E), "v6-M" ones those of the Armv6-M manual (ARM DDI 0419E), and "v8-M"
 * ones the rules of the Armv8-M manual (ARM DDI 0553). */
#include "nh_cortex.h"

#include <stdio.h>
#include <string.h>

#define BIT(n) (1u << (n))
#define NEVER UINT64_MAX

/* xPSR */
#define EPSR_T BIT(24)
/* ICI/IT, of which only the state of an IT block is used: a load of many registers is not left halfway,
 * it begins anew. */
#define EPSR_IT(state) (((state) & 3) << 25 | ((state) & 0xfc) << 8)
#define IT_OF(psr) (((psr) >> 25 & 3) | ((psr) >> 8 & 0xfc))
#define FRAME_SFPA BIT(20) /* of the stacked one: what CONTROL.SFPA was */
#define ALIGNED BIT(9)     /* of the stacked one: the frame was moved down by 4 */

/* CONTROL */
#define NPRIV BIT(0)
#define SPSEL BIT(1)
#define FPCA BIT(2)
#define SFPA BIT(3) /* secure code has used floating point */

/* SCR and CCR */
#define SLEEPONEXIT BIT(1)
#define SLEEPDEEP BIT(2)
#define SEVONPEND BIT(4)
#define NONBASETHRDENA BIT(0)
#define USERSETMPEND BIT(1)
#define STKALIGN BIT(9)
#define UNALIGN_TRP BIT(3)
#define DIV_0_TRP BIT(4)
#define STKOFHFNMIGN BIT(10)

/* CFSR, HFSR */
#define IACCVIOL BIT(0)
#define IBUSERR BIT(8)
#define PRECISERR BIT(9)
#define IMPRECISERR BIT(10)
#define UNSTKERR BIT(11)
#define STKERR BIT(12)
#define BFARVALID BIT(15)
#define UNDEFINSTR BIT(16)
#define INVSTATE BIT(17)
#define INVPC BIT(18)
#define NOCP BIT(19)
#define STKOF BIT(20)
#define UNALIGNED BIT(24)
#define DIVBYZERO BIT(25)
#define NO_VECTOR BIT(31) /* only in `refused`: a HardFault whatever else is enabled */
#define VECTTBL BIT(1)
#define FORCED BIT(30)
#define DEBUGEVT BIT(31)

/* FPCCR */
#define ASPEN BIT(31)
#define LSPEN BIT(30)
#define LSPACT BIT(0)

#define TICK_ENABLE BIT(0)
#define TICKINT BIT(1)
#define CLKSOURCE BIT(2)

#define TRCENA BIT(24)
#define CYCCNTENA BIT(0)

enum {
    IN_WFI = 1,
    IN_WFE = 2,

    /* Cycles from a request to the first instruction of its handler with memory that does not
     * wait: 12 on the M4 (its TRM, 3.9.1), 15 on the M0+ (its TRM, 3.6). From one handler into the
     * next 6 on the M4, and 8 on the M0+, whose TRM does not say: measured on an RP2040 (from_first_to_second in
     * examples/truth/records/rp2040-exact-silicon-b2.txt). Lazy stacking leaves the first as it is, stacking S0 to S15
     * and FPSCR at once makes 29 of them (Arm AN298). What the vector table and the frame wait for is not added. An
     * estimate for the M33, of which Arm publishes no cycles: like the M4. */
    ENTRY_M4 = 12,
    ENTRY_M0PLUS = 15,
    ENTRY_FLOAT = 17,
    TAIL_CHAIN_M4 = 6,
    TAIL_CHAIN_M0PLUS = 8,
    /* An estimate: eight registers and the first fetch, less what the jump costs. */
    RETURN = 8,
};

static bool small(const nh_cortex_chip *k) {
    return k->kind == NH_CORTEX_M0PLUS;
}

static bool has_float(const nh_cortex_chip *k) {
    return k->kind != NH_CORTEX_M0PLUS && k->kind != NH_CORTEX_M3;
}

static uint32_t tail_chain(const nh_cortex_chip *k) {
    return small(k) ? TAIL_CHAIN_M0PLUS : TAIL_CHAIN_M4;
}

static bool later(const nh_cortex_chip *k) {
    return k->kind == NH_CORTEX_M33;
}
static bool secure(const nh_cortex_chip *k) {
    return later(k) && k->secure;
}

/* ------------------------------------------------------------------- time */

/* 1000 cycles take exactly period_fs picoseconds. The runtime rounds the times of instructions
 * down to picoseconds, as nh_cortex_time() does; the 2000 fs make up for both. */
uint64_t nh_cortex_cycle(nh_part *p, const void *state) {
    const nh_cortex *c = state;
    nh_time now = nh_now(p);
    if (!c->period_fs || now <= c->clock_time)
        return c->clock_cycle;
    nh_time gone = now - c->clock_time, thousands = gone / c->period_fs;
    return c->clock_cycle + thousands * 1000 + (gone % c->period_fs * 1000 + 2000) / c->period_fs;
}

nh_time nh_cortex_time(const void *state, uint64_t cycle) {
    const nh_cortex *c = state;
    if (cycle <= c->clock_cycle)
        return c->clock_time;
    if (!c->period_fs || cycle == NEVER)
        return NH_NEVER;
    uint64_t n = cycle - c->clock_cycle;
    return c->clock_time + n / 1000 * c->period_fs + n % 1000 * c->period_fs / 1000;
}

/* The cycle under way keeps its start and takes the new length. */
void nh_cortex_clock(nh_part *p, void *state, uint64_t period_fs, uint32_t wait) {
    nh_cortex *c = state;
    uint64_t cycle = nh_cortex_cycle(p, c);
    c->clock_time = c->period_fs ? nh_cortex_time(c, cycle) : nh_now(p);
    c->clock_cycle = cycle;
    c->period_fs = period_fs;
    if (period_fs)
        nh_core_clock(p, period_fs, wait);
}

/* -------------------------------------------------------------- priorities */

static bool has(const uint32_t *set, int n) {
    return set[n / 32] >> n % 32 & 1;
}

static void put(uint32_t *set, int n, bool on) {
    uint32_t bit = BIT(n % 32);
    set[n / 32] = on ? set[n / 32] | bit : set[n / 32] & ~bit;
}

static int words(const nh_cortex_chip *k) {
    return (NH_CORTEX_IRQ0 + k->irqs + 31) / 32;
}

/* The bits of a priority that decide who interrupts whom, B1.5.4 */
static int group(const nh_cortex_chip *k, const nh_cortex *c, int priority) {
    return priority < 0 || small(k) ? priority : priority & (0xff << (c->prigroup + 1));
}

static int priority_of(const nh_cortex *c, int n) {
    return n <= NH_CORTEX_HARDFAULT ? n - 4 : c->priority[n];
}

/* The most important exception under way, whatever the masks say. */
static int running(const nh_cortex_chip *k, const nh_cortex *c) {
    int now = 256;
    for (int w = 0; w < words(k); w++)
        for (uint32_t rest = c->active[w]; rest; rest &= rest - 1) {
            int its = group(k, c, priority_of(c, 32 * w + __builtin_ctz(rest)));
            now = its < now ? its : now;
        }
    return now;
}

/* What the core is doing now is as important as this; less is more. */
static int level(const nh_cortex_chip *k, const nh_cortex *c, bool with_primask) {
    int now = running(k, c);
    if (c->basepri && group(k, c, (int)c->basepri) < now)
        now = group(k, c, (int)c->basepri);
    if (c->primask && with_primask && now > 0)
        now = 0;
    if (c->faultmask && now > -1)
        now = -1;
    return now;
}

/* The most important exception that waits and is enabled, or 0. Equal ones: the lower number. */
static int first_pending(const nh_cortex_chip *k, const nh_cortex *c) {
    int best = 0;
    for (int w = 0; w < words(k); w++)
        for (uint32_t rest = c->pending[w] & (c->enabled[w] | (w ? 0 : 0xffff)); rest; rest &= rest - 1) {
            int n = 32 * w + __builtin_ctz(rest);
            if (!best || priority_of(c, n) < priority_of(c, best))
                best = n;
        }
    return best;
}

/* The exception that would be taken now, or 0. */
static int ready(const nh_cortex_chip *k, const nh_cortex *c, bool with_primask) {
    int n = first_pending(k, c);
    return n && group(k, c, priority_of(c, n)) < level(k, c, with_primask) ? n : 0;
}

/* Whether what waits ends the sleep, B1.5.17 and B1.5.19: WFI ends even if PRIMASK keeps the
 * interrupt from being taken. */
static bool rouses(const nh_cortex_chip *k, const nh_cortex *c) {
    return c->sleeping == IN_WFI ? ready(k, c, false) : c->event || ready(k, c, true);
}

/* Has the core looked after once the present callback allows it. */
static void check(const nh_cortex_chip *k, nh_cortex *c) {
    if (!c->locked && (c->sleeping ? rouses(k, c) : ready(k, c, true)))
        c->looks = 1;
}

static void pend(const nh_cortex_chip *k, nh_cortex *c, int n) {
    if (has(c->pending, n))
        return;
    put(c->pending, n, true);
    if (c->scr & SEVONPEND)
        c->event = 1;
    check(k, c);
}

static void unpend(const nh_cortex_chip *k, nh_cortex *c, int n) {
    put(c->pending, n, false);
    if (has(c->line, n) && !has(c->active, n))
        pend(k, c, n);
}

static int exception_of(nh_part *p, const nh_cortex_chip *k, int irq) {
    if (irq >= 0 && irq < k->irqs)
        return NH_CORTEX_IRQ0 + irq;
    nh_fault(p, "the model raises interrupt %d, which this chip does not have", irq);
    return 0;
}

void nh_cortex_line(nh_part *p, const nh_cortex_chip *k, void *state, int irq, bool on) {
    nh_cortex *c = state;
    int n = exception_of(p, k, irq);
    if (!n || has(c->line, n) == on)
        return;
    put(c->line, n, on);
    if (on)
        pend(k, c, n);
}

void nh_cortex_pulse(nh_part *p, const nh_cortex_chip *k, void *state, int irq) {
    int n = exception_of(p, k, irq);
    if (n)
        pend(k, state, n);
}

void nh_cortex_nmi(nh_part *p, const nh_cortex_chip *k, void *state) {
    (void)p;
    pend(k, state, NH_CORTEX_NMI);
}

void nh_cortex_wakes(nh_part *p, const nh_cortex_chip *k, void *state) {
    (void)p;
    nh_cortex *c = state;
    c->event = 1;
    check(k, c);
}

/* ---------------------------------------------------------------- SysTick */

/* B3.3. The counter gets to 0, one clock later takes SYST_RVR and goes down again. */

static uint64_t tick_step(const nh_cortex_chip *k, const nh_cortex *c) {
    return c->tick_ctrl & CLKSOURCE ? 1 : (uint64_t)k->systick_divider;
}

/* It is 0 since the cycle `was`. */
static void tick_begin(const nh_cortex_chip *k, nh_cortex *c, uint64_t was) {
    c->tick_was = was;
    c->tick_top = c->tick_load;
    c->tick_zero = c->tick_load ? was + (c->tick_load + 1ull) * tick_step(k, c) : NEVER;
}

static void tick_follow(const nh_cortex_chip *k, nh_cortex *c, uint64_t now) {
    if (!(c->tick_ctrl & TICK_ENABLE) || c->tick_zero > now)
        return;
    uint64_t was = c->tick_zero, span = (c->tick_load + 1ull) * tick_step(k, c);
    if (c->tick_load)
        was += (now - was) / span * span;
    tick_begin(k, c, was);
    c->tick_flag = 1;
    if (c->tick_ctrl & TICKINT)
        pend(k, c, NH_CORTEX_SYSTICK);
}

static uint32_t tick_value(const nh_cortex_chip *k, const nh_cortex *c, uint64_t now) {
    if (!(c->tick_ctrl & TICK_ENABLE))
        return c->tick_held;
    if (c->tick_zero == NEVER)
        return 0;
    uint64_t step = tick_step(k, c), left = (c->tick_zero - now + step - 1) / step;
    return left > c->tick_top ? 0 : (uint32_t)left;
}

static void tick_control(const nh_cortex_chip *k, nh_cortex *c, uint64_t now, uint32_t value) {
    uint32_t held = tick_value(k, c, now), changed = c->tick_ctrl ^ value;
    c->tick_ctrl = value;
    if (!(changed & (TICK_ENABLE | CLKSOURCE)))
        return;
    c->tick_held = held;
    if (!(value & TICK_ENABLE))
        return;
    if (held) {
        c->tick_top = held;
        c->tick_was = now;
        c->tick_zero = now + held * tick_step(k, c);
    } else {
        tick_begin(k, c, now);
    }
}

static void tick_write(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t reg, uint32_t value) {
    uint64_t now = nh_cortex_cycle(p, c);
    tick_follow(k, c, now);
    bool runs = c->tick_ctrl & TICK_ENABLE;
    if (reg == 0x10) {
        if (!(value & CLKSOURCE) && !k->systick_divider)
            value |= CLKSOURCE;
        tick_control(k, c, now, value & 7);
    } else if (reg == 0x14) {
        bool empty = runs && !tick_value(k, c, now);
        c->tick_load = value & 0xffffff;
        if (empty)
            tick_begin(k, c, c->tick_zero == NEVER ? now : c->tick_was);
    } else if (reg == 0x18) {
        c->tick_held = 0;
        c->tick_flag = 0;
        if (runs)
            tick_begin(k, c, now);
    }
}

static uint32_t tick_read(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t reg) {
    uint64_t now = nh_cortex_cycle(p, c);
    tick_follow(k, c, now);
    if (reg == 0x10) {
        uint32_t value = c->tick_ctrl | c->tick_flag << 16;
        if (!c->tick_flag && (!(c->tick_ctrl & TICK_ENABLE) || c->tick_zero == NEVER))
            nh_core_steady(p, NH_NEVER);
        else if (!c->tick_flag && c->tick_zero > now + 1)
            nh_core_steady(p, c->tick_zero - now - 1);
        c->tick_flag = 0;
        return value;
    }
    if (reg == 0x18)
        return tick_value(k, c, now);
    nh_core_steady(p, NH_NEVER);
    return reg == 0x14 ? c->tick_load : k->calibration;
}

/* ---------------------------------------------------------- cycle counter */

/* DWT_CYCCNT, C1.8. It stands while the core sleeps, which the manual leaves to the maker. */
static uint32_t cyccnt(nh_part *p, const nh_cortex *c) {
    return c->cyccnt_runs ? (uint32_t)(nh_cortex_cycle(p, c) - c->cyccnt_base) : c->cyccnt_held;
}

static void cyccnt_set(nh_part *p, nh_cortex *c, uint32_t value) {
    c->cyccnt_held = value;
    c->cyccnt_runs = (c->demcr & TRCENA) && (c->dwt_ctrl & CYCCNTENA) && !c->sleeping;
    c->cyccnt_base = nh_cortex_cycle(p, c) - value;
    nh_core_counts(p, false);
}

/* -------------------------------------------------- floating-point context */

/* CPACR. On the M4 the manual wants the same access for CP10 and CP11 (B3.2.20); the M33 ignores
 * the second, as the datasheet of the RP2350 says of it in table 236, and its SDK sets only the first. */
static bool float_on(const nh_cortex_chip *k, const nh_cortex *c) {
    uint32_t first = c->cpacr >> 20 & 3, second = c->cpacr >> 22 & 3;
    bool user = c->control & NPRIV && !c->ipsr;
    return has_float(k) && (first == 3 || (first == 1 && !user)) && (first == second || later(k));
}

static void float_ready(const nh_cortex_chip *k, nh_cortex *c) {
    bool on = float_on(k, c);
    uint32_t used = FPCA | (secure(k) ? SFPA : 0);
    c->cpu.no_float = has_float(k) && (!on || c->fpccr & LSPACT || ((c->control & used) != used && c->fpccr & ASPEN));
}

static void float_store(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t at) {
    for (uint32_t i = 0; i < 16; i++)
        k->write(p, c, at + 4 * i, c->cpu.s[i], 4);
    k->write(p, c, at + 64, c->cpu.flags[NH_FPSCR], 4);
}

/* -------------------------------------------------------------- the flags */

/* APSR: N Z C V Q in bits 31 to 27, GE in 19 to 16, all others 0. */
static uint32_t apsr(const nh_cortex *c) {
    const uint32_t *f = c->cpu.flags;
    return f[NH_FLAG_N] << 31 | f[NH_FLAG_Z] << 30 | f[NH_FLAG_C] << 29 | f[NH_FLAG_V] << 28 | f[NH_FLAG_Q] << 27 |
           f[NH_FLAG_GE] << 16;
}

static void set_apsr(const nh_cortex_chip *k, nh_cortex *c, uint32_t value) {
    uint32_t *f = c->cpu.flags;
    f[NH_FLAG_N] = value >> 31;
    f[NH_FLAG_Z] = value >> 30 & 1;
    f[NH_FLAG_C] = value >> 29 & 1;
    f[NH_FLAG_V] = value >> 28 & 1;
    f[NH_FLAG_Q] = small(k) ? 0 : value >> 27 & 1;
    f[NH_FLAG_GE] = !has_float(k) ? 0 : value >> 16 & 0xf;
}

/* -------------------------------------------------------------- the stack */

static bool on_psp(const nh_cortex *c) {
    return !c->ipsr && c->control & SPSEL;
}

static void swap_sp(nh_cortex *c) {
    uint32_t other = c->banked_sp;
    c->banked_sp = c->cpu.x[13];
    c->cpu.x[13] = other;
}

/* v8-M: which limit the stack pointer in use has now. */
static void limit_ready(const nh_cortex_chip *k, nh_cortex *c) {
    if (!later(k))
        return;
    uint32_t limit = on_psp(c) ? c->psplim : c->msplim;
    if (c->ccr & STKOFHFNMIGN && level(k, c, true) < 0)
        limit = 0;
    c->cpu.x[NH_LIMIT_REGISTER] = limit;
    c->cpu.traps = (c->cpu.traps & ~NH_TRAP_STACK) | (limit ? NH_TRAP_STACK : 0);
}

/* After any change of the mode, the masks or CONTROL. */
static void follow(const nh_cortex_chip *k, nh_cortex *c) {
    float_ready(k, c);
    limit_ready(k, c);
}

/* A stack frame, B1.5.6: R0 to R3, R12, LR, where to go on, xPSR. */
static const uint8_t framed[] = {0, 1, 2, 3, 12, 14};

/* Bits 6 and 0 of EXC_RETURN speak of the secure state, and are 0 on a core that does not know it. */
#define OF_SECURE 0x41u

/* Returns EXC_RETURN and leaves the core in handler mode on the main stack. */
static uint32_t push(nh_part *p, const nh_cortex_chip *k, nh_cortex *c) {
    uint32_t *x = c->cpu.x;
    bool psp = on_psp(c), wide = c->control & FPCA, align = wide || c->ccr & STKALIGN;
    uint32_t moved = align ? x[13] & 4 : 0, at = x[13] - (wide ? 0x68 : 0x20) - moved;
    uint32_t psp_selected = later(k) ? c->control & SPSEL : psp;
    uint32_t back = 0xffffffe1u | (wide ? 0 : 0x10) | (c->ipsr ? 0 : 8) | (psp_selected ? 4 : 0);
    back ^= later(k) && !secure(k) ? OF_SECURE : 0;
    if (c->cpu.traps & NH_TRAP_STACK && at < x[NH_LIMIT_REGISTER]) {
        nh_fault(p, "an exception would save registers at 0x%08x, below the limit 0x%08x of the stack", (unsigned)at,
                 (unsigned)x[NH_LIMIT_REGISTER]);
        c->refused = STKOF;
        x[13] = x[NH_LIMIT_REGISTER];
        if (psp)
            swap_sp(c);
        return back;
    }
    for (uint32_t i = 0; i < 6; i++)
        k->write(p, c, at + 4 * i, x[framed[i]], 4);
    k->write(p, c, at + 24, c->cpu.pc, 4);
    uint32_t psr = apsr(c) | EPSR_T | EPSR_IT(c->cpu.within) | c->ipsr;
    k->write(p, c, at + 28, psr | (moved ? ALIGNED : 0) | (c->control & SFPA ? FRAME_SFPA : 0), 4);
    if (wide && c->fpccr & LSPEN) {
        c->fpcar = at + 0x20;
        c->fpccr |= LSPACT;
    } else if (wide) {
        float_store(p, k, c, at + 0x20);
    }
    if (c->refused) {
        c->refused = STKERR;
        nh_fault(p, "the stack pointer 0x%08x is no memory in which an exception could save registers",
                 (unsigned)x[13]);
    }
    x[13] = at;
    if (psp)
        swap_sp(c);
    return back;
}

static void pop(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t kind, uint32_t *psr) {
    uint32_t *x = c->cpu.x;
    bool wide = !(kind & 0x10);
    c->control &= ~(SPSEL | FPCA | SFPA);
    if (kind & 4) {
        c->control |= SPSEL;
        if (kind & 8)
            swap_sp(c);
    }
    uint32_t at = x[13];
    for (uint32_t i = 0; i < 6; i++)
        x[framed[i]] = k->read(p, c, at + 4 * i, 4);
    c->cpu.pc = k->read(p, c, at + 24, 4) & ~1u;
    *psr = k->read(p, c, at + 28, 4);
    if (wide) {
        c->control |= FPCA;
        if (c->fpccr & LSPACT) {
            c->fpccr &= ~LSPACT;
        } else {
            for (uint32_t i = 0; i < 16; i++)
                c->cpu.s[i] = k->read(p, c, at + 0x20 + 4 * i, 4);
            c->cpu.flags[NH_FPSCR] = k->read(p, c, at + 0x60, 4);
        }
    }
    if (c->refused) {
        c->refused = UNSTKERR;
        nh_fault(p, "the stack pointer 0x%08x is no memory from which an exception could return", (unsigned)at);
    }
    x[13] = at + (wide ? 0x68 : 0x20) + (*psr & ALIGNED && (wide || c->ccr & STKALIGN) ? 4 : 0);
    if (secure(k) && *psr & FRAME_SFPA)
        c->control |= SFPA;
    set_apsr(k, c, *psr);
    c->cpu.within = small(k) ? 0 : IT_OF(*psr);
    c->cpu.flags[NH_MONITOR] = 0;
}

/* ------------------------------------------------------------- exceptions */

static const char *name_of(const nh_cortex_chip *k, int n, char text[32]) {
    static const char *const own[] = {
        [NH_CORTEX_NMI] = "NMI",           [NH_CORTEX_HARDFAULT] = "HardFault",   [NH_CORTEX_MEMMANAGE] = "MemManage",
        [NH_CORTEX_BUSFAULT] = "BusFault", [NH_CORTEX_USAGEFAULT] = "UsageFault", [NH_CORTEX_SVCALL] = "SVCall",
        [NH_CORTEX_DEBUGMON] = "DebugMon", [NH_CORTEX_PENDSV] = "PendSV",         [NH_CORTEX_SYSTICK] = "SysTick",
    };
    if (n < NH_CORTEX_IRQ0)
        return own[n] ? own[n] : "a reserved exception";
    int irq = n - NH_CORTEX_IRQ0;
    if (k->irq_names && k->irq_names[irq])
        return k->irq_names[irq];
    snprintf(text, 32, "interrupt %d", irq);
    return text;
}

/* B1.5.15. Only a reset helps; a watchdog can bring it. */
static void lock_up(nh_part *p, nh_cortex *c, const char *why) {
    nh_fault(p, "the core locks up at 0x%08x: %s", (unsigned)c->cpu.pc, why);
    c->locked = 1;
    c->cpu.asleep = 1;
}

/* Goes to the handler of an exception, B1.5.6. `cycles` from now on and `late` more. */
static void begin(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, int n, uint32_t lr, uint32_t cycles,
                  nh_time late) {
    c->cpu.x[14] = lr;
    c->cpu.flags[NH_MONITOR] = 0;
    c->ipsr = (uint32_t)n;
    c->control &= ~(SPSEL | FPCA | SFPA);
    put(c->active, n, true);
    put(c->pending, n, false);
    c->event = 1;
    follow(k, c);

    uint32_t broken = c->refused;
    c->refused = 0;
    uint32_t handler = k->read(p, c, c->vtor + 4 * (uint32_t)n, 4);
    char text[32];
    if (c->refused || !(handler & 1)) {
        nh_fault(p, "%s has no handler: its vector at 0x%08x is 0x%08x", name_of(k, n, text),
                 (unsigned)(c->vtor + 4 * (uint32_t)n), (unsigned)handler);
        c->hfsr |= c->refused ? VECTTBL : 0;
        if (n <= NH_CORTEX_HARDFAULT) {
            lock_up(p, c, "there is no handler for this fault");
            return;
        }
        broken |= c->refused ? NO_VECTOR : INVSTATE;
    }
    /* What went wrong on the way comes before the first instruction of the handler. */
    c->refused = broken;
    c->looks |= broken != 0;
    c->cpu.pc = handler & ~1u;
    c->cpu.within = 0;

    uint64_t cycle = nh_cortex_cycle(p, c);
    c->entering = (uint32_t)n;
    c->entry_end = cycle + cycles + (c->period_fs ? late * 1000 / c->period_fs : 0);
    /* The runtime rounds the place of the core down each time. A picosecond makes up for that;
     * otherwise a core that never sleeps would fall behind its own clock. */
    nh_core_resume(p, late + nh_cortex_time(c, cycle + cycles) - nh_cortex_time(c, cycle) + 1);
}

static void take(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, int n, nh_time late) {
    if (c->entering && nh_cortex_cycle(p, c) < c->entry_end) {
        /* Late arrival, B1.5.6: the registers are on the stack already. The other one waits. */
        int other = (int)c->entering;
        put(c->active, other, false);
        put(c->pending, other, true);
        uint64_t left = c->entry_end - nh_cortex_cycle(p, c), least = tail_chain(k);
        begin(p, k, c, n, c->cpu.x[14], (uint32_t)(least > left ? least : left), 0);
        return;
    }
    uint32_t cycles = small(k) ? ENTRY_M0PLUS : ENTRY_M4;
    if (c->control & FPCA && !(c->fpccr & LSPEN))
        cycles += ENTRY_FLOAT;
    uint32_t lr = push(p, k, c);
    begin(p, k, c, n, lr, cycles, late);
}

/* An exception that an instruction causes. If its own handler cannot run now it is a HardFault,
 * B1.5.14, and if that cannot either the core locks up. */
static void raise(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, int n, uint32_t why) {
    if (!small(k))
        c->cfsr |= why;
    bool off = n >= NH_CORTEX_MEMMANAGE && n <= NH_CORTEX_USAGEFAULT && (small(k) || !(c->shcsr & BIT(n + 12)));
    int now = level(k, c, true);
    if (n != NH_CORTEX_HARDFAULT && (off || n == NH_CORTEX_DEBUGMON || group(k, c, priority_of(c, n)) >= now)) {
        if (!small(k))
            c->hfsr |= n == NH_CORTEX_DEBUGMON ? DEBUGEVT : FORCED;
        n = NH_CORTEX_HARDFAULT;
    }
    if (n == NH_CORTEX_HARDFAULT && now <= -1)
        lock_up(p, c, "a fault while it handles HardFault or NMI");
    else
        take(p, k, c, n, 0);
}

/* An exception that found no room for its frame causes another before it has begun (DerivedLateArrival,
 * B1.5.6): the more important of the two comes first, and the other one waits. */
static void take_derived(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t why) {
    int other = (int)c->entering, n = why & STKOF ? NH_CORTEX_USAGEFAULT : NH_CORTEX_BUSFAULT;
    if (!small(k))
        c->cfsr |= why;
    if (small(k) || !(c->shcsr & BIT(n + 12))) {
        n = NH_CORTEX_HARDFAULT;
        c->hfsr |= small(k) ? 0 : FORCED;
    }
    if (n == NH_CORTEX_HARDFAULT && other <= NH_CORTEX_HARDFAULT) {
        lock_up(p, c, "there is no room to save registers for HardFault or NMI");
        return;
    }
    put(c->active, other, false);
    put(c->pending, other, true);
    put(c->pending, n, true);
    int next = ready(k, c, true);
    uint64_t now = nh_cortex_cycle(p, c), left = c->entry_end > now ? c->entry_end - now : 0, least = tail_chain(k);
    begin(p, k, c, next ? next : other, c->cpu.x[14], (uint32_t)(least > left ? least : left), 0);
}

/* The return from a handler, B1.5.8. */
static void leave(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t kind) {
    int n = (int)c->ipsr, nested = 0;
    for (int w = 0; w < words(k); w++)
        nested += __builtin_popcount(c->active[w]);
    uint32_t to = kind & 0xf;
    bool thread = to == 9 || to == 13, plain = kind & 0x10;
    bool shape = (kind & 0xffffffe0u) == 0xffffffe0u && (thread || to == 1) && (plain || !small(k));
    bool fits = thread ? nested == 1 || c->ccr & NONBASETHRDENA : nested != 1;
    if (later(k)) {
        /* It may name the stack of the program for a handler, which is on the other one all the same. */
        uint32_t usual = secure(k) ? kind : kind ^ OF_SECURE;
        thread = usual & 8;
        shape = (usual & 0xffffffe3u) == 0xffffffe1u;
        fits = true;
    }
    if (!shape || !has(c->active, n) || !fits) {
        nh_fault(p, "return from an exception with 0x%08x, which does not fit to what the core is doing",
                 (unsigned)kind);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, INVPC);
        return;
    }
    if (secure(k) ? running(k, c) >= 0 : n != NH_CORTEX_NMI)
        c->faultmask = 0;
    put(c->active, n, false);
    if (has(c->line, n))
        pend(k, c, n);
    c->event = 1;
    c->entering = 0;
    int next = ready(k, c, true);
    if (next) {
        begin(p, k, c, next, kind, tail_chain(k), 0);
        return;
    }
    uint32_t psr;
    pop(p, k, c, kind, &psr);
    c->ipsr = thread ? 0 : psr & 0x1ff;
    follow(k, c);
    if (c->refused) {
        c->looks = 1;
        return;
    }
    if (thread ? psr & 0x1ff : !(psr & 0x1ff)) {
        nh_fault(p, "return from an exception to a frame of another mode: its xPSR is 0x%08x", (unsigned)psr);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, INVPC);
        return;
    }
    if (!(psr & EPSR_T)) {
        nh_fault(p, "return from an exception to a frame without the Thumb bit: its xPSR is 0x%08x", (unsigned)psr);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, INVSTATE);
        return;
    }
    uint64_t cycle = nh_cortex_cycle(p, c);
    nh_core_resume(p, nh_cortex_time(c, cycle + RETURN) - nh_cortex_time(c, cycle));
}

/* ------------------------------------------------------------------ sleep */

static void fall_asleep(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t how) {
    c->sleeping = how;
    if (rouses(k, c)) {
        c->sleeping = 0;
        c->event = how == IN_WFE ? 0 : c->event;
        nh_core_passes(p);
        return;
    }
    cyccnt_set(p, c, c->cyccnt_runs ? (uint32_t)(nh_cortex_cycle(p, c) - c->cyccnt_base) : c->cyccnt_held);
    c->cpu.asleep = 1;
    if (k->sleep)
        k->sleep(p, c, true, c->scr & SLEEPDEEP);
}

/* Returns how long the core takes to go on, up to the beginning of a cycle. */
static nh_time wake_up(nh_part *p, const nh_cortex_chip *k, nh_cortex *c) {
    if (c->sleeping == IN_WFE)
        c->event = 0;
    c->sleeping = 0;
    nh_time late = k->sleep ? k->sleep(p, c, false, c->scr & SLEEPDEEP) : 0;
    cyccnt_set(p, c, c->cyccnt_held);
    if (!c->period_fs)
        return late;
    uint64_t cycle = nh_cortex_cycle(p, c) + late * 1000 / c->period_fs + 1;
    return nh_cortex_time(c, cycle) - nh_now(p);
}

/* The only place that changes what the core does next, beside nh_cortex_event(). */
void nh_cortex_look(nh_part *p, const nh_cortex_chip *k, void *state) {
    nh_cortex *c = state;
    if (c->reset_wanted) {
        nh_cortex_reason why = (nh_cortex_reason)(c->reset_wanted - 1);
        c->reset_wanted = 0;
        k->reset(p, c, why);
        return;
    }
    tick_follow(k, c, nh_cortex_cycle(p, c));
    if (!c->looks)
        return;
    c->looks = 0;
    if (c->locked)
        return;
    if (c->refused) {
        uint32_t why = c->refused;
        c->refused = 0;
        if (c->entering && why & (STKERR | STKOF) && !(why & (NO_VECTOR | INVSTATE))) {
            take_derived(p, k, c, why);
            return;
        }
        c->entering = 0;
        if (why & NO_VECTOR)
            raise(p, k, c, NH_CORTEX_HARDFAULT, 0);
        else
            raise(p, k, c, why & (INVSTATE | STKOF) ? NH_CORTEX_USAGEFAULT : NH_CORTEX_BUSFAULT, why);
        return;
    }
    bool slept = c->sleeping;
    if (slept && !rouses(k, c))
        return;
    nh_time late = slept ? wake_up(p, k, c) : 0;
    int n = ready(k, c, true);
    if (n)
        take(p, k, c, n, late);
    else if (slept)
        nh_core_resume(p, late);
}

nh_time nh_cortex_due(const void *state) {
    const nh_cortex *c = state;
    if (c->looks || c->reset_wanted)
        return c->clock_time;
    bool ticks = (c->tick_ctrl & (TICK_ENABLE | TICKINT)) == (TICK_ENABLE | TICKINT);
    return ticks && !c->locked ? nh_cortex_time(c, c->tick_zero) : NH_NEVER;
}

void nh_cortex_refuses(nh_part *p, void *state, uint32_t addr, bool write) {
    nh_cortex *c = state;
    (void)p;
    c->looks = 1;
    if (c->refused)
        return;
    c->refused = write ? IMPRECISERR : PRECISERR | BFARVALID;
    if (!write)
        c->bfar = addr;
}

/* ----------------------------------------------------------------- events */

/* APSR, IPSR and EPSR in one, B5.2.2. EPSR reads as 0. */
static uint32_t mrs(nh_part *p, const nh_cortex_chip *k, const nh_cortex *c, uint32_t from) {
    bool user = c->control & NPRIV && !c->ipsr;
    if (from < 8 && from != 4)
        return (from & 1 ? c->ipsr : 0) | (from & 4 ? 0 : apsr(c));
    if (from == 8 || from == 9)
        return user ? 0 : (from == 9) == on_psp(c) ? c->cpu.x[13] : c->banked_sp;
    if (later(k) && (from == NH_CORTEX_MSPLIM || from == NH_CORTEX_PSPLIM))
        return user ? 0 : from == NH_CORTEX_MSPLIM ? c->msplim : c->psplim;
    if (from == 20)
        return c->control;
    if (from == NH_CORTEX_PRIMASK)
        return user ? 0 : c->primask;
    if (!small(k) && (from == NH_CORTEX_BASEPRI || from == NH_CORTEX_BASEPRI_MAX))
        return user ? 0 : c->basepri;
    if (!small(k) && from == NH_CORTEX_FAULTMASK)
        return user ? 0 : c->faultmask;
    nh_fault(p, "MRS from the special register %u, which this core does not have", (unsigned)from);
    return 0;
}

static void msr(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t to, uint32_t value) {
    if (c->control & NPRIV && !c->ipsr)
        return;
    if (to == 8 || to == 9) {
        *((to == 9) == on_psp(c) ? &c->cpu.x[13] : &c->banked_sp) = value & ~3u;
    } else if (to == 20) {
        bool was = on_psp(c);
        /* v8-M lets a handler write SPSEL, which selects nothing before it returns. */
        uint32_t can = NPRIV | (c->ipsr && !later(k) ? 0 : SPSEL) | (has_float(k) ? FPCA : 0) | (secure(k) ? SFPA : 0);
        c->control = (c->control & ~can) | (value & can);
        if (on_psp(c) != was)
            swap_sp(c);
        follow(k, c);
    } else if (later(k) && (to == NH_CORTEX_MSPLIM || to == NH_CORTEX_PSPLIM)) {
        *(to == NH_CORTEX_MSPLIM ? &c->msplim : &c->psplim) = value & ~7u;
        limit_ready(k, c);
    } else if (to > 7) {
        nh_fault(p, "MSR to the special register %u, which this core does not have", (unsigned)to);
    }
}

/* The masks, B5.2.3. Whoever waits behind them comes with the next nh_cortex_look(). */
uint32_t nh_cortex_csr(nh_part *p, const nh_cortex_chip *k, void *state, int csr, nh_csr_op op, uint32_t value,
                       bool write) {
    nh_cortex *c = state;
    uint32_t old = mrs(p, k, c, (uint32_t)csr);
    if (!write || (c->control & NPRIV && !c->ipsr))
        return old;
    uint32_t next = op == NH_CSR_SET ? old | value : op == NH_CSR_CLEAR ? old & ~value : value;
    if (csr == NH_CORTEX_PRIMASK) {
        c->primask = next & 1;
    } else if (small(k)) {
        return old; /* mrs() has complained */
    } else if (csr == NH_CORTEX_FAULTMASK) {
        if (!(next & 1) || level(k, c, true) > -1)
            c->faultmask = next & 1;
        limit_ready(k, c);
    } else {
        next &= 0xff & (0xff00u >> k->priority_bits);
        if (csr == NH_CORTEX_BASEPRI || (csr == NH_CORTEX_BASEPRI_MAX && next && (!old || next < old)))
            c->basepri = next;
    }
    check(k, c);
    return old;
}

static void bad_fetch(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t to) {
    /* Bit 0 of an address for Thumb has been taken off, and one that was 0 is 1. */
    if (c->ipsr && (later(k) ? to >> 24 == 0xff : to >> 28 == 0xf && !(to & 1))) {
        leave(p, k, c, to ^ 1);
        return;
    }
    if (to & 1) {
        nh_fault(p, "jump to 0x%08x without bit 0: this core knows Thumb instructions only", (unsigned)(to & ~1u));
        c->cpu.pc = to & ~1u;
        raise(p, k, c, NH_CORTEX_USAGEFAULT, INVSTATE);
        return;
    }
    nh_fault(p, "the program ran to 0x%08x, where there is no code", (unsigned)to);
    raise(p, k, c, NH_CORTEX_BUSFAULT, IBUSERR);
}

static void float_starts(nh_part *p, const nh_cortex_chip *k, nh_cortex *c) {
    if (!float_on(k, c)) {
        nh_fault(p, "a floating-point instruction at 0x%08x while the unit is off (CPACR)", (unsigned)c->cpu.pc);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, NOCP);
        return;
    }
    if (c->fpccr & LSPACT) {
        c->fpccr &= ~LSPACT;
        float_store(p, k, c, c->fpcar);
        if (c->refused)
            nh_fault(p, "floating-point registers cannot be saved at 0x%08x", (unsigned)c->fpcar);
        uint64_t cycle = nh_cortex_cycle(p, c);
        nh_core_resume(p, nh_cortex_time(c, cycle + ENTRY_FLOAT) - nh_cortex_time(c, cycle));
    }
    uint32_t used = FPCA | (secure(k) ? SFPA : 0);
    if (c->fpccr & ASPEN && (c->control & used) != used) {
        c->cpu.flags[NH_FPSCR] = c->fpdscr;
        c->control |= used;
    }
    float_ready(k, c);
}

void nh_cortex_flags(void *state, uint32_t value) {
    uint32_t *f = ((nh_cortex *)state)->cpu.flags;
    f[NH_FLAG_N] = value >> 31;
    f[NH_FLAG_Z] = value >> 30 & 1;
    f[NH_FLAG_C] = value >> 29 & 1;
    f[NH_FLAG_V] = value >> 28 & 1;
}

void nh_cortex_returns(nh_part *p, void *state, uint32_t cycles) {
    nh_cortex *c = state;
    uint64_t cycle = nh_cortex_cycle(p, c);
    /* Without bit 0 or into nothing: as after BX LR, the next fetch says so. */
    c->cpu.pc = c->cpu.x[14] ^ 1;
    nh_core_resume(p, nh_cortex_time(c, cycle + cycles) - nh_cortex_time(c, cycle));
}

/* C2.4.40 of the Armv8-M manual; pc is behind the instruction. Whether it is conditional has been looked at. */
static void coprocessor(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t arg) {
    uint32_t insn = 0xeu << 28 | (arg & 1) << 28 | (arg & 2 ? 0xcu : 0xeu) << 24 | arg >> 8;
    uint32_t which = insn >> 8 & 7, access = c->cpacr >> 2 * which & 3;
    bool user = c->control & NPRIV && !c->ipsr;
    if (access == 3 || (access == 1 && !user)) {
        if (k->coprocessor(p, c, insn))
            return;
        c->cpu.pc -= 4;
        nh_fault(p, "instruction 0x%08x at 0x%08x, which coprocessor %u does not have", (unsigned)insn,
                 (unsigned)c->cpu.pc, (unsigned)which);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, UNDEFINSTR);
        return;
    }
    c->cpu.pc -= 4;
    if (k->coprocessors >> which & 1)
        nh_fault(p, "an instruction for coprocessor %u at 0x%08x while it is off (CPACR)", (unsigned)which,
                 (unsigned)c->cpu.pc);
    else
        nh_fault(p, "an instruction at 0x%08x for coprocessor %u, which this chip does not have", (unsigned)c->cpu.pc,
                 (unsigned)which);
    raise(p, k, c, NH_CORTEX_USAGEFAULT, NOCP);
}

/* The registers of the System Control Space begin here. */
#define SCS 0xe000e000u
#define ROM_TABLE 0xe00ff000u
#define DWT 0xe0001000u
#define ITM 0xe0000000u

static uint32_t unknown(nh_part *p, uint32_t addr, const char *what) {
    nh_core_steady(p, 0);
    nh_fault(p, "%s 0x%08x, a register of the core that is not modelled or does not exist", what, (unsigned)addr);
    return 0;
}

/* ------------------------------------------------ the memory protection unit */

enum { MPU_ENABLE = 1, HFNMIENA = 2, PRIVDEFENA = 4 };
#define MPU_VALID 0x10u /* of RBAR up to v7-M: its lowest bits name the region */

static bool of_mpu(uint32_t reg) {
    return reg >= 0xd90 && reg <= 0xdc4;
}

/* Which of the pairs from 0xd9c on a register belongs to, and the region that it speaks of. The others stand
 * for the first on v7-M, and for the regions beside it on v8-M. */
static uint32_t mpu_region(const nh_cortex_chip *k, const nh_cortex *c, uint32_t reg) {
    uint32_t pair = (reg - 0xd9c) / 8;
    return later(k) && pair ? (c->mpu_rnr & ~3u) + pair : c->mpu_rnr;
}
static bool mpu_pair(const nh_cortex_chip *k, uint32_t reg) {
    return reg >= 0xd9c && reg <= (small(k) ? 0xda0 : 0xdb8);
}

static uint32_t mpu_read(nh_part *p, const nh_cortex_chip *k, const nh_cortex *c, uint32_t reg) {
    if (reg == 0xd90)
        return NH_CORTEX_REGIONS << 8;
    if (reg == 0xd94)
        return c->mpu_ctrl;
    if (reg == 0xd98)
        return c->mpu_rnr;
    if (mpu_pair(k, reg)) {
        uint32_t region = mpu_region(k, c, reg);
        return reg & 4 ? c->mpu_rbar[region] | (later(k) ? 0 : region) : c->mpu_limit[region];
    }
    if (later(k) && reg >= 0xdc0)
        return c->mpu_mair[(reg - 0xdc0) / 4];
    return unknown(p, SCS + reg, "a read of");
}

static bool mpu_select(nh_part *p, nh_cortex *c, uint32_t region) {
    if (region >= NH_CORTEX_REGIONS) {
        nh_fault(p, "the memory protection unit has no region %u, only %d", (unsigned)region, NH_CORTEX_REGIONS);
        return false;
    }
    c->mpu_rnr = region;
    return true;
}

static void mpu_write(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t reg, uint32_t value) {
    if (reg == 0xd90)
        return;
    if (reg == 0xd94) {
        c->mpu_ctrl = value & (MPU_ENABLE | HFNMIENA | PRIVDEFENA);
        if (value & MPU_ENABLE)
            nh_note_once(p, "the program protects memory (MPU): an access that a real chip would stop goes on here");
    } else if (reg == 0xd98) {
        mpu_select(p, c, value & 0xff);
    } else if (mpu_pair(k, reg) && reg & 4) {
        if (!later(k) && value & MPU_VALID && !mpu_select(p, c, value & 0xf))
            return;
        /* A region has 256 bytes at the least on v6-M, and 32 on the others. */
        c->mpu_rbar[mpu_region(k, c, reg)] = value & (small(k) ? ~0xffu : later(k) ? ~0u : ~0x1fu);
    } else if (mpu_pair(k, reg)) {
        /* v6-M has no TEX. */
        c->mpu_limit[mpu_region(k, c, reg)] = value & (small(k) ? 0x1707ff3f : later(k) ? 0xffffffef : 0x173fff3f);
    } else if (later(k) && reg >= 0xdc0) {
        c->mpu_mair[(reg - 0xdc0) / 4] = value;
    } else {
        unknown(p, SCS + reg, "a write to");
    }
}

/* TT_RESP, D1.2.268 of the Armv8-M manual, with everything in the secure state. A chip may number the regions of
 * its own map, which IREGION would tell; that is left out and IRVALID says so. */
static uint32_t test_target(nh_part *p, const nh_cortex_chip *k, const nh_cortex *c, uint32_t form, uint32_t address) {
    enum { MRVALID = 1 << 16, R = 1 << 18, RW = 1 << 19, S = 1 << 22 };
    if (form & 2 && !secure(k))
        nh_fault(p, "TTA on a core without the Security Extension");
    uint32_t state = secure(k) ? S : 0;
    if (c->control & NPRIV && !c->ipsr)
        return state; /* the program may not know */
    bool on = c->mpu_ctrl & MPU_ENABLE && (c->mpu_ctrl & HFNMIENA || level(k, c, true) >= 0);
    if (!on || nh_cortex_owns(address))
        return state | R | RW;
    int matches = 0;
    uint32_t at = 0;
    for (uint32_t i = 0; i < NH_CORTEX_REGIONS; i++) {
        uint32_t limit = c->mpu_limit[i];
        if (limit & 1 && address >= (c->mpu_rbar[i] & ~0x1fu) && address <= (limit | 0x1f)) {
            matches++;
            at = i;
        }
    }
    bool user = form & 1;
    if (matches != 1) /* where two overlap nobody may go */
        return state | (!matches && !user && c->mpu_ctrl & PRIVDEFENA ? R | RW : 0);
    uint32_t access = c->mpu_rbar[at] >> 1 & 3;
    state |= MRVALID | at;
    return user && !(access & 1) ? state : state | R | (access & 2 ? 0 : RW);
}

/* What the instructions agree on with this model. pc is behind the instruction. */
static void core(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t arg) {
    uint32_t number = arg >> 8 & 0xff, reg = arg >> 16 & 0xf;
    if (arg & NH_CORTEX_COPROCESSOR) {
        coprocessor(p, k, c, arg);
        return;
    }
    switch (arg & 0xff) {
    case NH_CORTEX_SEV:
        c->event = 1;
        break;
    case NH_CORTEX_MRS:
        c->cpu.x[reg] = mrs(p, k, c, number);
        break;
    case NH_CORTEX_MSR:
        msr(p, k, c, number, c->cpu.x[reg]);
        break;
    case NH_CORTEX_TEST_TARGET:
        c->cpu.x[reg] = test_target(p, k, c, number, c->cpu.x[arg >> 20 & 0xf]);
        break;
    case NH_CORTEX_FLOAT_MODE:
        nh_fault(p, "FPSCR asks for a way to calculate that is not modelled: only rounding to the nearest, with "
                    "subnormal numbers");
    }
}

void nh_cortex_event(nh_part *p, const nh_cortex_chip *k, void *state, nh_cpu_event event, uint32_t arg) {
    nh_cortex *c = state;
    unsigned pc = c->cpu.pc;
    tick_follow(k, c, nh_cortex_cycle(p, c));
    c->entering = 0;
    switch (event) {
    case NH_CPU_WFI:
        fall_asleep(p, k, c, IN_WFI);
        break;
    case NH_CPU_WFE:
        fall_asleep(p, k, c, IN_WFE);
        break;
    case NH_CPU_CORE:
        core(p, k, c, arg);
        break;
    case NH_CPU_BAD_FETCH:
        bad_fetch(p, k, c, arg);
        break;
    case NH_CPU_ECALL:
        c->cpu.pc += 2;
        raise(p, k, c, NH_CORTEX_SVCALL, 0);
        break;
    case NH_CPU_FLOAT:
        float_starts(p, k, c);
        break;
    case NH_CPU_EBREAK:
        nh_fault(p, "BKPT at 0x%08x, and no debugger is there", pc);
        raise(p, k, c, NH_CORTEX_DEBUGMON, 0);
        break;
    case NH_CPU_LOAD_MISALIGNED:
    case NH_CPU_STORE_MISALIGNED:
        nh_fault(p, "access to 0x%08x, which is not aligned, at 0x%08x", (unsigned)arg, pc);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, UNALIGNED);
        break;
    case NH_CPU_DIVIDE:
        nh_fault(p, "division by zero at 0x%08x, for which CCR has the trap set", pc);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, DIVBYZERO);
        break;
    case NH_CPU_STACK:
        nh_fault(p, "the stack pointer would go to 0x%08x at 0x%08x, below its limit 0x%08x", (unsigned)arg, pc,
                 (unsigned)c->cpu.x[NH_LIMIT_REGISTER]);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, STKOF);
        break;
    case NH_CPU_ILLEGAL:
    default:
        nh_fault(p, "illegal instruction 0x%04x at 0x%08x", (unsigned)arg, pc);
        raise(p, k, c, NH_CORTEX_USAGEFAULT, UNDEFINSTR);
    }
    if (!c->ipsr && c->scr & SLEEPONEXIT && event == NH_CPU_BAD_FETCH && !c->looks && !c->locked)
        fall_asleep(p, k, c, IN_WFI);
    check(k, c);
    nh_cortex_look(p, k, c);
}

/* -------------------------------------------------------------- registers */

/* Sixteen or thirty-two lines of a register of the NVIC, in which line n is bit n. */
static uint32_t lines(const nh_cortex_chip *k, const uint32_t *set, uint32_t word) {
    uint32_t next = word + 1 < NH_CORTEX_WORDS ? set[word + 1] : 0;
    int left = k->irqs - 32 * (int)word;
    return (set[word] >> 16 | next << 16) & (left >= 32 ? ~0u : left > 0 ? BIT(left) - 1 : 0);
}

static void nvic_write(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t reg, uint32_t value) {
    uint32_t word = reg >> 2 & 7, kind = reg >> 7;
    int left = k->irqs - 32 * (int)word;
    uint32_t have = left >= 32 ? ~0u : left > 0 ? BIT(left) - 1 : 0;
    /* Clearing all lines without counting them is common, and those that do not exist ignore it. */
    if (value & ~have && !(kind & 1))
        nh_fault(p, "the interrupt controller has no line %d", 32 * (int)word + __builtin_ctz(value & ~have));
    for (uint32_t rest = value & have; rest; rest &= rest - 1) {
        int n = NH_CORTEX_IRQ0 + 32 * (int)word + __builtin_ctz(rest);
        if (kind < 2)
            put(c->enabled, n, !kind);
        else if (kind == 2)
            pend(k, c, n);
        else
            unpend(k, c, n);
    }
    check(k, c);
}

static uint32_t icsr(const nh_cortex_chip *k, const nh_cortex *c) {
    int others = 0, waits = 0;
    for (int w = 0; w < words(k); w++) {
        uint32_t active = c->active[w];
        if ((uint32_t)w == c->ipsr / 32)
            active &= ~BIT(c->ipsr % 32);
        others += active != 0;
        waits |= (c->pending[w] & (w ? ~0u : 0xffff0000u)) != 0;
    }
    return c->ipsr | (uint32_t)(c->ipsr && !others) << 11 | (uint32_t)first_pending(k, c) << 12 |
           (uint32_t)waits << 22 | (uint32_t)has(c->pending, NH_CORTEX_SYSTICK) << 26 |
           (uint32_t)has(c->pending, NH_CORTEX_PENDSV) << 28 | (uint32_t)has(c->pending, NH_CORTEX_NMI) << 31;
}

static uint32_t handlers(const nh_cortex_chip *k, const nh_cortex *c) {
    uint32_t s = c->shcsr, on = c->active[0], waits = c->pending[0];
    s |= (on >> 4 & 1) | (on >> 5 & 1) << 1 | (on >> 6 & 1) << 3 | (on >> 11 & 1) << 7 | (on >> 12 & 1) << 8;
    s |= (on >> 14 & 1) << 10 | (on >> 15 & 1) << 11;
    if (later(k))
        s |= (on >> 3 & 1) << 2 | (on >> 2 & 1) << 5 | (waits >> 3 & 1) << 21;
    return s | (waits >> 6 & 1) << 12 | (waits >> 4 & 1) << 13 | (waits >> 5 & 1) << 14 | (waits >> 11 & 1) << 15;
}

static bool is_priority(const nh_cortex_chip *k, uint32_t reg) {
    return (reg >= 0x400 && reg < 0x400 + (uint32_t)k->irqs) || (reg >= 0xd18 && reg < 0xd24);
}

static int priority_at(uint32_t reg) {
    return reg < 0xd18 ? NH_CORTEX_IRQ0 + (int)(reg - 0x400) : 4 + (int)(reg - 0xd18);
}

/* Registers of the NVIC for interrupts that this chip does not have: they read as 0 and ignore what is written. */
static bool of_no_line(const nh_cortex_chip *k, uint32_t reg) {
    bool bits = reg >= 0x100 && reg < 0x340 && (reg & 0x60) == 0x20;
    return !small(k) && (bits || (reg >= 0x400 + (uint32_t)k->irqs && reg < 0x5f0));
}

/* Registers of the unit for floating point, on a core without one; and ACTLR, which came to the M3 with r2p0. */
static bool of_float(const nh_cortex_chip *k, uint32_t reg) {
    return !has_float(k) && (reg == 0x008 || reg == 0xd88 || (reg >= 0xf34 && reg <= 0xf48));
}

/* Which of the system handlers this core has. */
static bool has_handler(const nh_cortex_chip *k, int n) {
    if (n >= NH_CORTEX_IRQ0)
        return n < NH_CORTEX_IRQ0 + k->irqs;
    return n == NH_CORTEX_SVCALL || n >= NH_CORTEX_PENDSV ||
           (!small(k) && (n <= NH_CORTEX_USAGEFAULT || n == NH_CORTEX_DEBUGMON)) ||
           (secure(k) && n == NH_CORTEX_SECUREFAULT);
}

/* Of a whole word. */
static uint32_t scs_read(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t reg) {
    if (reg >= 0x10 && reg < 0x20)
        return tick_read(p, k, c, reg);
    nh_core_steady(p, NH_NEVER);
    if (reg >= 0x100 && reg < 0x320 && !(reg & 0x60))
        return lines(k, reg < 0x200 ? c->enabled : reg < 0x300 ? c->pending : c->active, reg >> 2 & 7);
    if (is_priority(k, reg)) {
        uint32_t value = 0;
        for (int i = 0; i < 4; i++)
            if (priority_at(reg) + i < NH_CORTEX_EXCEPTIONS)
                value |= (uint32_t)c->priority[priority_at(reg) + i] << 8 * i;
        return value;
    }
    if (of_no_line(k, reg))
        return 0;
    if (of_mpu(reg))
        return mpu_read(p, k, c, reg);
    bool large = !small(k);
    switch (reg) {
    case 0xd00: /* r0p1, but r1p1 of the M3 */
        return later(k) ? k->cpuid : !large ? 0x410cc601 : has_float(k) ? 0x410fc241 : 0x411fc231;
    case 0xd04:
        return icsr(k, c);
    case 0xd08:
        return c->vtor;
    case 0xd0c:
        return 0xfa050000 | (large ? c->prigroup << 8 : 0);
    case 0xd10:
        return c->scr;
    case 0xd14:
        return large ? c->ccr : c->ccr | 8;
    case 0xd24:
        return large ? handlers(k, c) : handlers(k, c) & 0x8000;
    case 0xdf0: /* DHCSR: no debugger */
        return 0;
    }
    if (!large || of_float(k, reg))
        return unknown(p, SCS + reg, "a read of");
    switch (reg) {
    case 0x004:
        return (uint32_t)(k->irqs - 1) / 32;
    case 0x008:
        return c->actlr;
    case 0xd28:
        return c->cfsr;
    case 0xd2c:
        return c->hfsr;
    case 0xd34:
        return c->mmfar;
    case 0xd38:
        return c->bfar;
    case 0xd88:
        return c->cpacr;
    case 0xdfc:
        return c->demcr;
    case 0xf34:
        return c->fpccr;
    case 0xf38:
        return c->fpcar;
    case 0xf3c:
        return c->fpdscr;
    case 0xf40: /* MVFR0 to MVFR2, M4 TRM table 7-2 */
        return 0x10110021;
    case 0xf44:
        return 0x11000011;
    case 0xf48: /* FPv5 rounds as instructions say, and chooses */
        return later(k) ? 0x40 : 0;
    }
    if (secure(k) && reg >= 0xdd0 && reg <= 0xde8) /* SAU_TYPE: eight regions, all off */
        return reg == 0xdd0 ? 8 : 0;
    if (secure(k) && (reg == 0xd8c || (reg >= 0x380 && reg < 0x3c0))) /* nothing is for the other state */
        return 0;
    return unknown(p, SCS + reg, "a read of");
}

static void aircr_write(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t value) {
    if (value >> 16 != 0x05fa) {
        nh_fault(p, "a write of 0x%08x to AIRCR without the key 0x05fa has no effect", (unsigned)value);
        return;
    }
    if (value & BIT(0) && !small(k) && !later(k))
        nh_fault(p, "VECTRESET, a reset of the core alone, is not modelled");
    if (secure(k) && value & (BIT(13) | BIT(14)))
        nh_fault(p, "exceptions of the non-secure state (AIRCR.BFHFNMINS, AIRCR.PRIS) are not modelled");
    if (value & BIT(2))
        c->reset_wanted = 1 + NH_CORTEX_SYSRESETREQ;
    if (!small(k))
        c->prigroup = value >> 8 & 7;
}

/* Of a whole word. */
static void scs_write(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t reg, uint32_t value) {
    bool large = !small(k);
    if (reg >= 0x10 && reg < 0x20) {
        tick_write(p, k, c, reg, value);
        return;
    }
    if (reg >= 0x100 && reg < 0x300 && !(reg & 0x60)) {
        nvic_write(p, k, c, reg - 0x100, value);
        return;
    }
    if (of_no_line(k, reg)) {
        /* To enable one, or to let it wait, is a mistake. */
        if (value && reg < 0x300 && !(reg & 0x80))
            nh_fault(p, "the interrupt controller has no line %d", (int)(8 * (reg & 0x7f)) + __builtin_ctz(value));
        return;
    }
    if (of_mpu(reg)) {
        mpu_write(p, k, c, reg, value);
        return;
    }
    switch (reg) {
    case 0xd04:
        if (value & BIT(31))
            pend(k, c, NH_CORTEX_NMI);
        else if (value & BIT(30) && later(k))
            put(c->pending, NH_CORTEX_NMI, false);
        if (value & BIT(28))
            pend(k, c, NH_CORTEX_PENDSV);
        else if (value & BIT(27))
            put(c->pending, NH_CORTEX_PENDSV, false);
        if (value & BIT(26))
            pend(k, c, NH_CORTEX_SYSTICK);
        else if (value & BIT(25))
            put(c->pending, NH_CORTEX_SYSTICK, false);
        return;
    case 0xd08: /* bits 6 to 0 do not exist; the table lies at a multiple of its length */
        if (value & 0x7f || value & 4 * (uint32_t)(NH_CORTEX_IRQ0 + k->irqs - 1))
            nh_fault(p, "the vector table at 0x%08x is not aligned to its length", (unsigned)value);
        c->vtor = value & ~0x7fu;
        return;
    case 0xd0c:
        aircr_write(p, k, c, value);
        return;
    case 0xd10:
        c->scr = value & (SLEEPONEXIT | SLEEPDEEP | SEVONPEND | (secure(k) ? BIT(3) : 0));
        return;
    case 0xd14:
        if (large) {
            c->ccr = later(k) ? (value & 0x51a) | STKALIGN | NONBASETHRDENA : value & 0x31b;
            c->cpu.traps = (value & UNALIGN_TRP ? NH_TRAP_UNALIGNED : 0) | (value & DIV_0_TRP ? NH_TRAP_DIVISION : 0);
            limit_ready(k, c);
        }
        return;
    }
    if (!large || of_float(k, reg)) {
        unknown(p, SCS + reg, "a write to");
        return;
    }
    if (secure(k) && reg >= 0x380 && reg < 0x3c0) {
        if (value)
            nh_fault(p, "interrupts for the non-secure state (NVIC_ITNS) are not modelled");
        return;
    }
    if (secure(k) && (reg == 0xd8c || (reg >= 0xdd4 && reg <= 0xde8))) {
        if (reg == 0xdd4 && value)
            nh_fault(p, "the security attribution unit is not modelled: all memory stays secure");
        return; /* what the other state may use, and regions that stay off */
    }
    switch (reg) {
    case 0x008:
        c->actlr = value & (later(k) ? 0x20001605 : 0x307);
        return;
    case 0xd24:
        if (value & 0xffff & ~handlers(k, c))
            nh_fault(p, "writing which handlers are active (SHCSR) is not modelled");
        c->shcsr = value & (secure(k) ? 0xf0000 : 0x70000);
        return;
    case 0xd28:
        c->cfsr &= ~value;
        return;
    case 0xd2c:
        c->hfsr &= ~value;
        return;
    case 0xd34:
        c->mmfar = value;
        return;
    case 0xd38:
        c->bfar = value;
        return;
    case 0xd88: {
        uint32_t fields = 0x00f00000;
        for (uint32_t n = 0; n < 8; n++)
            if (k->coprocessors >> n & 1)
                fields |= 3u << 2 * n;
        c->cpacr = value & fields;
        float_ready(k, c);
        return;
    }
    case 0xdfc: {
        uint32_t count = cyccnt(p, c);
        c->demcr = value & 0x010f07f1;
        cyccnt_set(p, c, count);
        return;
    }
    case 0xf00:
        if ((int)(value & 0x1ff) < k->irqs)
            pend(k, c, NH_CORTEX_IRQ0 + (int)(value & 0x1ff));
        return;
    case 0xf34:
        if (secure(k) && value & (BIT(26) | BIT(27) | BIT(28)))
            nh_fault(p, "FPCCR asks for registers to be hidden from the non-secure state, which is not modelled");
        c->fpccr = (value & (ASPEN | LSPEN | 0x17b)) | (secure(k) ? BIT(2) : 0);
        float_ready(k, c);
        return;
    case 0xf38:
        c->fpcar = value & ~7u;
        return;
    case 0xf3c:
        c->fpdscr = value & 0x07c00000;
        return;
    }
    unknown(p, SCS + reg, "a write to");
}

/* Who made the chip, from the identification at the end of the ROM table: the CoreSight architecture on
 * PIDR0 to PIDR7 and CIDR0 to CIDR3, which debuggers read, and programs that run on the chips of one maker only. The
 * number of the part and its revision, which no manual of a chip here names, are left at 0. */
static bool in_rom_table(const nh_cortex_chip *k, uint32_t addr) {
    return k->designer && addr >= ROM_TABLE + 0xfd0 && addr < ROM_TABLE + 0x1000;
}
static uint32_t rom_table(const nh_cortex_chip *k, uint32_t addr) {
    uint32_t maker = k->designer & 0x7f;
    const uint8_t words[12] = {(uint8_t)(k->designer >> 7), 0, 0,    0,    0,    (uint8_t)(maker << 4),
                               (uint8_t)(8 | maker >> 4),   0, 0x0d, 0x10, 0x05, 0xb1};
    return words[(addr - ROM_TABLE - 0xfd0) / 4];
}

static uint32_t trace_read(nh_part *p, const nh_cortex_chip *k, const nh_cortex *c, uint32_t addr) {
    /* Nobody listens to the trace port: its control registers read as switched off. */
    if (!small(k) && (addr == ITM + 0xe80 || addr == ITM + 0xe00))
        return 0;
    if (small(k) || addr >> 12 != DWT >> 12 || addr > DWT + 4)
        return unknown(p, addr, "a read of");
    if (!(c->demcr & TRCENA)) {
        nh_fault(p, "the DWT unit is read while DEMCR.TRCENA is off");
        return 0;
    }
    if (addr == DWT) {
        nh_core_steady(p, NH_NEVER);
        return c->dwt_ctrl | 0x40000000; /* four comparators, M4 TRM 9.3 */
    }
    if (c->cyccnt_runs)
        nh_core_counts(p, true);
    else
        nh_core_steady(p, NH_NEVER);
    return cyccnt(p, c);
}

static void trace_write(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t addr, uint32_t value) {
    if (!small(k) && (addr == DWT + 0xfb0 || addr == ITM + 0xfb0))
        return; /* the lock, which is open on this core */
    if (small(k) || addr >> 12 != DWT >> 12 || addr > DWT + 4) {
        unknown(p, addr, "a write to");
        return;
    }
    if (!(c->demcr & TRCENA)) {
        nh_fault(p, "the DWT unit is written while DEMCR.TRCENA is off");
        return;
    }
    if (addr == DWT + 4) {
        cyccnt_set(p, c, value);
        return;
    }
    if (value & 0x0fffffff & ~CYCCNTENA)
        nh_fault(p, "of DWT_CTRL only CYCCNTENA is modelled");
    uint32_t count = cyccnt(p, c);
    c->dwt_ctrl = value & CYCCNTENA;
    cyccnt_set(p, c, count);
}

/* Whether this access may be, B3.1.1 and v6-M B3.1.1. */
static bool allowed(nh_part *p, const nh_cortex_chip *k, nh_cortex *c, uint32_t addr, int bytes, bool write) {
    if (c->control & NPRIV && !c->ipsr && !(addr == SCS + 0xf00 && c->ccr & USERSETMPEND)) {
        nh_fault(p, "unprivileged code uses the register 0x%08x of the core", (unsigned)addr);
        nh_cortex_refuses(p, c, addr, write);
        return false;
    }
    uint32_t reg = addr - SCS;
    bool priorities = is_priority(k, reg) || (reg >= 0x400 && of_no_line(k, reg));
    bool parts = !small(k) && (priorities || reg >> 2 == 0xd28 >> 2);
    if (addr & (uint32_t)(bytes - 1) || (bytes != 4 && !parts)) {
        nh_fault(p, "the register at 0x%08x does not take accesses of %d byte%s", (unsigned)(addr & ~3u), bytes,
                 bytes > 1 ? "s" : "");
        return false;
    }
    return true;
}

uint32_t nh_cortex_read(nh_part *p, const nh_cortex_chip *k, void *state, uint32_t addr, int bytes) {
    nh_cortex *c = state;
    if (in_rom_table(k, addr))
        return addr & 3 ? 0 : rom_table(k, addr);
    if (!allowed(p, k, c, addr, bytes, false))
        return 0;
    if (addr >> 12 != SCS >> 12)
        return trace_read(p, k, c, addr);
    uint32_t value = scs_read(p, k, c, (addr - SCS) & ~3u);
    return bytes == 4 ? value : value >> 8 * (addr & 3) & (bytes == 2 ? 0xffff : 0xff);
}

void nh_cortex_write(nh_part *p, const nh_cortex_chip *k, void *state, uint32_t addr, uint32_t value, int bytes) {
    nh_cortex *c = state;
    if (!allowed(p, k, c, addr, bytes, true))
        return;
    if (addr >> 12 != SCS >> 12) {
        trace_write(p, k, c, addr, value);
        return;
    }
    uint32_t reg = addr - SCS;
    if (is_priority(k, reg) || (reg >= 0x400 && of_no_line(k, reg))) {
        for (int i = 0; i < bytes; i++)
            if (has_handler(k, priority_at(reg) + i))
                c->priority[priority_at(reg) + i] = value >> 8 * i & (0xff00u >> k->priority_bits) & 0xff;
    } else {
        scs_write(p, k, c, reg & ~3u, value << 8 * (reg & 3));
    }
    check(k, c);
}

/* ------------------------------------------------------------------ reset */

void nh_cortex_reset(nh_part *p, const nh_cortex_chip *k, void *state, nh_time delay) {
    nh_cortex *c = state, old = *c;
    memset((uint8_t *)c + sizeof(nh_cpu), 0, sizeof *c - sizeof(nh_cpu));
    memset(c->cpu.x, 0, sizeof c->cpu.x);
    c->period_fs = old.period_fs;
    c->clock_cycle = old.clock_cycle;
    c->clock_time = old.clock_time;
    /* B1.5.5 and C1.6: a reset of the system leaves the debug units alone. */
    c->demcr = old.demcr;
    c->dwt_ctrl = old.dwt_ctrl;
    cyccnt_set(p, c, old.cyccnt_runs ? (uint32_t)(nh_cortex_cycle(p, c) - old.cyccnt_base) : old.cyccnt_held);
    memcpy(c->line, old.line, sizeof c->line);
    memcpy(c->pending, old.line, sizeof c->line);

    /* PM0056 of ST, 4.4.7: the M3 of release r1p1 begins with stacks that are aligned to 4 bytes. */
    c->ccr = (k->kind == NH_CORTEX_M3 ? 0 : STKALIGN) | (later(k) ? NONBASETHRDENA : 0);
    c->cpu.traps = 0;
    c->fpccr = !has_float(k) ? 0 : ASPEN | LSPEN | (secure(k) ? BIT(2) : 0);
    c->tick_ctrl = k->systick_divider ? 0 : CLKSOURCE;
    c->cpu.x[14] = ~0u;
    c->vtor = k->vectors;
    c->cpu.x[13] = k->read(p, c, k->vectors, 4) & ~3u;
    uint32_t start = k->read(p, c, k->vectors + 4, 4);
    c->cpu.pc = start & ~1u;
    c->cpu.within = 0;
    if (nh_firmware_of(p)) {
        if (c->refused || !(start & 1)) {
            nh_fault(p, "the vector table starts the core at 0x%08x, which is no address of Thumb code",
                     (unsigned)start);
            lock_up(p, c, "it cannot start");
            return;
        }
    }
    c->refused = 0;
    c->looks = 0;
    nh_core_resume(p, delay);
}

void nh_cortex_power(nh_part *p, const nh_cortex_chip *k, void *state, nh_time delay) {
    nh_cortex_reset(p, k, state, delay);
}
