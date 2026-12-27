/* core.c - what surrounds the instructions: CSRs, interrupts, SysTick, sleep. */

#define MIE BIT(3)
#define MPIE BIT(7)
#define MPP (3u << 11) /* reads as 11b on this core */
#define MPOP BIT(23)
#define MPPOP BIT(24)

#define HWSTKEN BIT(0)
#define INESTEN BIT(1)
#define EABIEN BIT(2)

#define SLEEPONEXIT BIT(1)
#define SLEEPDEEP BIT(2)
#define WFITOWFE BIT(3)
#define SEVONPEND BIT(4)
#define SETEVENT BIT(5)
#define SYSRESET BIT(31)

#define PDDS BIT(1) /* of PWR_CTLR */

/* These two cannot be switched off. */
#define FIXED (BIT64(IRQ_NMI) | BIT64(IRQ_FAULT))
#define VECTORS ((BIT64(IRQ_COUNT) - BIT64(IRQ_WWDG)) | BIT64(IRQ_SYSTICK) | BIT64(IRQ_SOFTWARE))

enum {
    /* Cycles from a request to the first instruction of its handler. Measured by
     * others from pin to pin: 18 without, 20 with hardware stacking, less the
     * instructions of the handler. */
    ENTRY = 14,
    STACKING = 2,
    FRAME = 48, /* bytes that hardware stacking takes, QK table 3-3 */
};
#define WAKE_SLEEP (30 * NH_US)    /* DS table 3-13, typical */
#define WAKE_STANDBY (200 * NH_US) /* the same */

/* ------------------------------------------------------------- interrupts */

static int rank(const chip *c, int n) {
    if (n == IRQ_NMI || n == IRQ_FAULT)
        return n - 4;
    return c->priority[n] >> 6;
}

/* The interrupt that would be taken now, or 0. Equal priorities: the lower
 * number first, which QK leaves open. */
static int irq_ready(const chip *c) {
    uint64_t can = c->pending & ((c->mstatus & MIE ? c->enabled : 0) | FIXED);
    if (!can || c->level > 1)
        return 0;
    int best = 0;
    for (uint64_t rest = can; rest; rest &= rest - 1) {
        int n = __builtin_ctzll(rest);
        if (!best || rank(c, n) < rank(c, best))
            best = n;
    }
    if (c->level == 0)
        return best;
    /* Nesting: bit 7 of the priority decides. */
    int mine = rank(c, c->running[0]), its = rank(c, best);
    if (its < 0)
        return its < mine ? best : 0;
    return (c->intsyscr & INESTEN) && its < 2 && mine >= 2 ? best : 0;
}

/* Whether something else than its instructions awaits the core. */
static bool core_wanted(const chip *c) {
    return irq_ready(c) || (c->sleep == IN_WFE && c->event);
}

/* Has the core looked after once the present callback allows it. */
static void core_check(chip *c) {
    if (core_wanted(c))
        wait_for(c, WAIT_CORE, c->now);
}

static void irq_pend(chip *c, uint64_t set) {
    uint64_t fresh = set & ~c->pending;
    c->pending |= set;
    /* QK 5.2: only a new request counts as an event. */
    if (fresh & (c->sctlr & SEVONPEND ? ~0ull : c->enabled))
        c->event = true;
    core_check(c);
}

/* The request of a peripheral. While it stays, the interrupt becomes pending
 * again as soon as its handler has returned. */
static void irq_line(chip *c, int n, bool on) {
    if (on == ((c->line & BIT64(n)) != 0))
        return;
    c->line ^= BIT64(n);
    if (on)
        irq_pend(c, BIT64(n));
}

static bool is_running(const chip *c, int n) {
    return (c->level > 0 && c->running[0] == n) || (c->level > 1 && c->running[1] == n);
}

static uint64_t active(const chip *c) {
    uint64_t set = 0;
    for (int i = 0; i < c->level; i++)
        set |= BIT64(c->running[i]);
    return set;
}

/* QK 3.2 and 3.5: where the handler of vector n starts. */
static uint32_t handler_of(nh_part *p, chip *c, int n) {
    for (int i = 0; i < 2; i++)
        if ((c->vtfaddr[i] & 1) && (c->vtfidr >> (8 * i) & 0xff) == (uint32_t)n)
            return c->vtfaddr[i] & ~1u;
    uint32_t base = c->mtvec & ~3u, entry = base + (c->mtvec & 1 ? 4 * (uint32_t)n : 0);
    return c->mtvec & 2 ? bus_read(p, c, entry, 4) & ~1u : entry;
}

/* QK table 3-3: x1, x5 to x7 and x10 to x15 below the old stack pointer. */
static void stack(nh_part *p, chip *c, bool push) {
    static const uint8_t saved[] = {1, 5, 6, 7, 10, 11, 12, 13, 14, 15};
    uint32_t *x = c->cpu.x, top = push ? x[2] : x[2] + FRAME;
    for (int i = 0; i < 10; i++) {
        uint32_t at = top - 4 * (uint32_t)(i + 1);
        if (push)
            bus_write(p, c, at, x[saved[i]], 4);
        else
            x[saved[i]] = bus_read(p, c, at, 4);
    }
    x[2] = push ? top - FRAME : top;
}

/* Goes to the handler of a vector. The core arrives there `late` after now. */
static void enter(nh_part *p, chip *c, int n, uint32_t cause, nh_time late) {
    if (c->level == 1) {
        c->outer_mepc = c->mepc;
        c->outer_mcause = c->mcause;
    }
    c->mepc = c->cpu.pc;
    c->mcause = cause;
    c->running[c->level++] = (uint8_t)n;
    c->pending &= ~BIT64(n);
    bool stacks = c->intsyscr & HWSTKEN;
    uint32_t s = c->mstatus & MIE;
    /* QK 2.2: MIE goes away on entry to the last level only. */
    if (c->level < 2 && (c->intsyscr & INESTEN))
        s |= MPIE * (s != 0);
    else
        s = s ? MPIE : 0;
    s |= stacks ? MPOP : 0;
    s |= c->mstatus & MPOP ? MPPOP : 0;
    c->mstatus = s;
    if (stacks)
        stack(p, c, true);
    c->cpu.pc = handler_of(p, c, n);
    nh_time entry = time_of(c, c->cycle + ENTRY + (stacks ? STACKING : 0)) - time_of(c, c->cycle);
    /* The runtime rounds the place of the core down each time. A picosecond makes up for that;
     * otherwise a core that never sleeps would fall behind the edges of its own clock. */
    nh_core_resume(p, late + entry + 1);
}

/* An exception. The QK does not say what happens when no level is left; here
 * the core stands still until something resets the chip. */
static void trap(nh_part *p, chip *c, uint32_t cause) {
    if (c->level > 1 || is_running(c, IRQ_FAULT)) {
        nh_fault(p, "the core locks up: an exception (cause %u) at 0x%04x inside the last handler", (unsigned)cause,
                 (unsigned)c->cpu.pc);
        c->sleep = HALTED;
        c->cpu.asleep = 1;
        return;
    }
    enter(p, c, IRQ_FAULT, cause, 0);
}

/* mret. Start-up code also uses it outside of handlers to jump to main(). */
static void leave(nh_part *p, chip *c) {
    if (c->mstatus & MPOP)
        stack(p, c, false);
    c->cpu.pc = c->mepc & ~1u;
    uint32_t s = c->mstatus & (MPIE | MPPOP);
    c->mstatus = s | (s & MPIE ? MIE : 0) | (s & MPPOP ? MPOP : 0);
    if (!c->level)
        return;
    int n = c->running[--c->level];
    if (c->level == 1) {
        c->mepc = c->outer_mepc;
        c->mcause = c->outer_mcause;
    }
    irq_pend(c, c->line & BIT64(n));
}

/* ------------------------------------------------------------------ sleep */

static void core_event(chip *c) {
    c->event = true;
    core_check(c);
}

/* After an access of the core: one to nowhere raises an exception, which QK
 * table 3-2 calls imprecise. */
static void core_access(chip *c, uint32_t cause) {
    if (!c->bad_access)
        return;
    c->bus_error = cause;
    wait_for(c, WAIT_CORE, c->now);
}

static void fall_asleep(nh_part *p, chip *c) {
    /* QK 5.1 says that the bit turns "the subsequent WFI" into a WFE, and WCH sets
     * it before each one. */
    bool wfe = c->sctlr & WFITOWFE;
    c->sctlr &= ~WFITOWFE;
    if (wfe && c->event) {
        c->event = false;
        nh_core_passes(p);
        return;
    }
    if (irq_ready(c)) {
        nh_core_passes(p);
        return;
    }
    if (!wfe && !(c->mstatus & MIE))
        nh_fault(p, "WFI with interrupts disabled: only a reset can end this sleep");
    if (wfe && !(c->mstatus & MIE) && !(c->sctlr & SEVONPEND) && !c->even)
        nh_fault(p, "WFE with interrupts disabled and without SEVONPEND: whether an interrupt ends this sleep is "
                    "not documented");
    c->sleep = wfe ? IN_WFE : IN_WFI;
    c->cpu.asleep = 1;
    if ((c->sctlr & SLEEPDEEP) && (c->pwr_ctlr & PDDS))
        enter_standby(p, c);
    else if (!(c->ahb_on & AHB_SRAM)) /* RM 3.4.6: that counts in Sleep alone */
        refuse(p, "a RAM that stops in Sleep (SRAMEN in RCC_AHBPCENR)");
    supply_current(p, c);
}

/* Ends sleep if there is a reason to. Returns how long the core takes. */
static nh_time wake_up(nh_part *p, chip *c) {
    nh_time late = c->standby ? WAKE_STANDBY : WAKE_SLEEP;
    if (c->standby)
        leave_standby(p, c);
    c->sleep = AWAKE;
    c->event = false;
    supply_current(p, c);
    /* On to the next cycle of HCLK, so that the two stay in step. */
    uint64_t cycle = c->cycle + late * 1000 / c->period_fs + 1;
    return time_of(c, cycle) - c->now;
}

/* The only place that changes what the core does next. It runs in callbacks in
 * which the registers of the core are up to date, see nh_cpu.h. */
static void core_look(nh_part *p, chip *c) {
    if (c->reset_wanted) {
        chip_reset(p, c, c->reset_wanted);
        return;
    }
    if (c->sleep == HALTED)
        return;
    if (c->bus_error && !c->sleep) {
        uint32_t cause = c->bus_error;
        c->bus_error = 0;
        trap(p, c, cause);
        return;
    }
    int n = irq_ready(c);
    if (!n && !(c->sleep == IN_WFE && c->event))
        return;
    nh_time late = c->sleep ? wake_up(p, c) : 0;
    if (n)
        enter(p, c, n, BIT(31) | (uint32_t)n, late);
    else
        nh_core_resume(p, late);
}

static void complain(nh_part *p, const chip *c, nh_cpu_event event, uint32_t arg) {
    unsigned pc = c->cpu.pc;
    if (event == NH_CPU_ILLEGAL)
        nh_fault(p, "illegal instruction 0x%08x at 0x%04x", (unsigned)arg, pc);
    else if (event == NH_CPU_BAD_FETCH)
        nh_fault(p, "the program ran to 0x%08x, where there is no code", (unsigned)arg);
    else if (event == NH_CPU_LOAD_MISALIGNED || event == NH_CPU_STORE_MISALIGNED)
        nh_fault(p, "access to 0x%08x, which is not aligned, at 0x%04x", (unsigned)arg, pc);
}

void ch32v003_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    /* mcause, QK table 3-2 */
    static const uint8_t causes[] = {
        [NH_CPU_ECALL] = 11,          [NH_CPU_EBREAK] = 3,           [NH_CPU_ILLEGAL] = 2,
        [NH_CPU_LOAD_MISALIGNED] = 4, [NH_CPU_STORE_MISALIGNED] = 6, [NH_CPU_BAD_FETCH] = 1,
    };
    chip *c = state;
    begin(p, c);
    if (event == NH_CPU_WFI) {
        fall_asleep(p, c);
    } else if (event == NH_CPU_MRET) {
        leave(p, c);
        if (!c->level && (c->sctlr & SLEEPONEXIT) && !irq_ready(c))
            fall_asleep(p, c);
    } else {
        complain(p, c, event, arg);
        trap(p, c, causes[event]);
    }
    core_check(c);
    settle(p, c);
}

/* ------------------------------------------------------------------- CSRs */

/* QK table 7-1 and RM 18.2.1. The time matters only if an interrupt can be taken now. */
uint32_t ch32v003_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    chip *c = state;
    uint32_t *at = NULL, constant = 0, can = ~0u, fixed = 0;
    switch (csr) {
    case 0x300:
        at = &c->mstatus;
        can = MIE | MPIE | MPOP | MPPOP;
        fixed = MPP;
        break;
    case 0x305:
        at = &c->mtvec;
        break;
    case 0x340:
        at = &c->mscratch;
        break;
    case 0x341:
        at = &c->mepc;
        break;
    case 0x342:
        at = &c->mcause;
        break;
    case 0x7c0: /* what stops while a debugger halts the core: nothing to see here */
        at = &c->dbgmcu;
        can = 0x3305;
        break;
    case 0x804:
        at = &c->intsyscr;
        can = HWSTKEN | INESTEN;
        break;
    case 0x301:
        constant = 0x40800014;
        break;
    case 0xf12:
        constant = 0xdc68d841;
        break;
    case 0xf13:
        constant = 0xdc688001;
        break;
    case 0xf14: /* mhartid. QK does not name it, but RISC-V, volume II, 3.1.5, asks for it. */
        break;
    default:
        nh_fault(p, "CSR 0x%03x is not documented for this core", (unsigned)csr);
        return 0;
    }
    uint32_t old = at ? *at | fixed : constant;
    if (!write)
        return old;
    if (!at) {
        nh_fault(p, "CSR 0x%03x is read-only (QK 7)", (unsigned)csr);
        return old;
    }
    value = op == NH_CSR_SET ? old | value : op == NH_CSR_CLEAR ? old & ~value : value;
    uint32_t unknown = value & ~(can | fixed);
    if (csr == 0x804 && (unknown & EABIEN))
        refuse(p, "EABIEN in INTSYSCR");
    else if (unknown)
        nh_fault(p, "CSR 0x%03x has no bits 0x%08x on this core", (unsigned)csr, (unsigned)unknown);
    *at = value & can;
    if (csr == 0x305 && (value & 0x3fc))
        nh_fault(p, "the vector table at 0x%08x is not aligned to 1 KiB (QK 2.2)", (unsigned)(value & ~3u));
    if (core_wanted(c)) {
        begin(p, c);
        core_check(c);
        finish(p, c);
    }
    return old;
}

/* ---------------------------------------------------------------- SysTick */

enum { STK_CTLR = 0x00, STK_SR = 0x04, STK_CNTL = 0x08, STK_CMPLR = 0x10 };
#define STE BIT(0)
#define STIE BIT(1)
#define STCLK BIT(2)
#define STRE BIT(3)
#define SWIE BIT(31)

static uint32_t systick_divider(const chip *c) {
    return c->stk_ctlr & STCLK ? 1 : 8;
}

/* Counts until the counter arrives at the compare value the next time. */
static uint64_t systick_distance(const chip *c) {
    uint32_t n = c->stk_cmp - c->stk_cnt;
    return n ? n : c->stk_ctlr & STRE ? (uint64_t)c->stk_cmp + 1 : BIT64(32);
}

/* Counts on from the last time to now. */
static void systick_sync(chip *c) {
    if (!(c->stk_ctlr & STE)) {
        c->stk_base = c->cycle;
        return;
    }
    uint64_t n = (c->cycle - c->stk_base) / systick_divider(c);
    /* Counts until it starts again from 0 */
    uint64_t turn = (c->stk_ctlr & STRE && c->stk_cnt <= c->stk_cmp ? c->stk_cmp + 1ull : BIT64(32)) - c->stk_cnt;
    c->stk_base += n * systick_divider(c);
    if (n >= systick_distance(c))
        c->stk_flag = true;
    if (n < turn)
        c->stk_cnt += (uint32_t)n;
    else
        c->stk_cnt = (uint32_t)((n - turn) % (c->stk_ctlr & STRE ? c->stk_cmp + 1ull : BIT64(32)));
}

static void systick_plan(chip *c) {
    bool waits = (c->stk_ctlr & (STE | STIE)) == (STE | STIE) && !c->stk_flag;
    wait_for(c, WAIT_SYSTICK, waits ? c->stk_base + systick_distance(c) * systick_divider(c) : NEVER);
    irq_line(c, IRQ_SYSTICK, c->stk_flag && (c->stk_ctlr & STIE));
    irq_line(c, IRQ_SOFTWARE, c->stk_ctlr & SWIE);
}

static void systick_due(nh_part *p, chip *c) {
    (void)p;
    systick_sync(c);
    systick_plan(c);
}

/* Whether each cycle of the core belongs to one of HCLK, always so many later. The time of
 * cycle k is rounded down by k * period_fs % 1000 fs, and begin() must not notice that. */
static bool in_step(const chip *c) {
    nh_time core = c->cpu.epoch, here = c->clock_time;
    uint64_t period = c->period_fs, apart = (core > here ? core - here : here - core) % period * 1000 % period;
    return ((core > here ? apart : period - apart) + 2000) % period >= 999;
}

static uint32_t systick_read(nh_part *p, chip *c, uint32_t reg) {
    bool on = c->stk_ctlr & STE;
    systick_sync(c);
    switch (reg) {
    case STK_CTLR:
        nh_core_shows(p, &c->stk_ctlr, 4);
        return c->stk_ctlr;
    case STK_SR:
        stays(p, c, on && !c->stk_flag ? c->stk_base + systick_distance(c) * systick_divider(c) : NEVER);
        return c->stk_flag;
    case STK_CNTL:
        if (!on)
            stays(p, c, NEVER);
        else if ((c->stk_ctlr & STCLK) && !(c->stk_ctlr & STRE) && in_step(c))
            nh_core_counts(p, true);
        return c->stk_cnt;
    case STK_CMPLR:
        nh_core_shows(p, &c->stk_cmp, 4);
        return c->stk_cmp;
    }
    no_register(p, "SysTick", reg);
    return 0;
}

static void systick_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    systick_sync(c);
    nh_core_counts(p, false);
    switch (reg) {
    case STK_CTLR:
        c->stk_ctlr = value & (STE | STIE | STCLK | STRE | SWIE);
        break;
    case STK_SR:
        c->stk_flag = c->stk_flag && (value & 1);
        break;
    case STK_CNTL:
        c->stk_cnt = value;
        c->stk_base = c->cycle;
        break;
    case STK_CMPLR:
        c->stk_cmp = value;
        break;
    default:
        no_register(p, "SysTick", reg);
    }
    systick_plan(c);
}

/* ------------------------------------------------------------------- PFIC */

enum {
    PFIC_ISR = 0x000,
    PFIC_IPR = 0x020,
    PFIC_ITHRESDR = 0x040,
    PFIC_CFGR = 0x048,
    PFIC_GISR = 0x04c,
    PFIC_VTFIDR = 0x050,
    PFIC_VTFADDRR = 0x060,
    PFIC_IENR = 0x100,
    PFIC_IRER = 0x180,
    PFIC_IPSR = 0x200,
    PFIC_IPRR = 0x280,
    PFIC_IACTR = 0x300,
    PFIC_IPRIOR = 0x400,
    PFIC_SCTLR = 0xd10,
};

/* Whether this access is to the numbers of the vector table free interrupts,
 * which WCH's library writes byte by byte */
static bool to_vtfidr(uint32_t reg) {
    return reg >= PFIC_VTFIDR && reg < PFIC_VTFIDR + 4;
}

static bool pfic_takes(nh_part *p, int bytes) {
    if (bytes == 4)
        return true;
    nh_fault(p, "of the interrupt controller only IPRIOR and VTFIDR take accesses of %d byte%s", bytes,
             bytes > 1 ? "s" : "");
    return false;
}

static uint32_t pfic_read(nh_part *p, chip *c, uint32_t reg, int bytes) {
    if (reg >= PFIC_IPRIOR && reg < PFIC_IPRIOR + 256) {
        uint32_t v = 0;
        for (uint32_t i = 0, n = reg - PFIC_IPRIOR; i < 4; i++)
            v |= n + i < IRQ_COUNT ? (uint32_t)c->priority[n + i] << (8 * i) : 0;
        return v;
    }
    if (to_vtfidr(reg))
        return c->vtfidr >> 8 * (reg - PFIC_VTFIDR);
    if (!pfic_takes(p, bytes))
        return 0;
    stays(p, c, NEVER);
    uint32_t half = reg & 4 ? 32 : 0;
    switch (reg & ~4u) {
    case PFIC_ISR:
        return (uint32_t)((c->enabled | FIXED) >> half);
    case PFIC_IENR:
    case PFIC_IRER:
        return (uint32_t)(c->enabled >> half);
    case PFIC_IPR:
    case PFIC_IPSR:
    case PFIC_IPRR:
        return (uint32_t)(c->pending >> half);
    case PFIC_IACTR:
        return (uint32_t)(active(c) >> half);
    case PFIC_VTFADDRR:
        return c->vtfaddr[half != 0];
    }
    switch (reg) {
    case PFIC_ITHRESDR:
    case PFIC_CFGR:
        return 0;
    case PFIC_GISR:
        return (c->level > 1 ? 3 : c->level) | (c->level ? BIT(8) : 0) | (c->pending ? BIT(9) : 0);
    case PFIC_SCTLR:
        return c->sctlr;
    }
    no_register(p, "the interrupt controller", reg);
    return 0;
}

static void pfic_priority(chip *c, uint32_t first, uint32_t value, int bytes) {
    for (int i = 0; i < bytes; i++)
        if (first + (uint32_t)i < IRQ_COUNT)
            c->priority[first + (uint32_t)i] = value >> (8 * i) & 0xc0;
    core_check(c);
}

static void pfic_write(nh_part *p, chip *c, uint32_t reg, uint32_t value, int bytes) {
    if (reg >= PFIC_IPRIOR && reg < PFIC_IPRIOR + 256) {
        pfic_priority(c, reg - PFIC_IPRIOR, value, bytes);
        return;
    }
    if (to_vtfidr(reg)) {
        c->vtfidr = merged(c->vtfidr, value, reg - PFIC_VTFIDR, bytes) & 0xffff;
        return;
    }
    if (!pfic_takes(p, bytes))
        return;
    uint32_t half = reg & 4 ? 32 : 0;
    uint64_t set = (uint64_t)value << half;
    switch (reg & ~4u) {
    case PFIC_IENR:
        c->enabled |= set & VECTORS;
        core_check(c);
        return;
    case PFIC_IRER:
        c->enabled &= ~set;
        return;
    case PFIC_IPSR:
        irq_pend(c, set & (VECTORS | FIXED));
        return;
    case PFIC_IPRR:
        c->pending &= ~set;
        irq_pend(c, c->line & set & ~active(c));
        return;
    case PFIC_VTFADDRR:
        c->vtfaddr[half != 0] = value;
        return;
    }
    switch (reg) {
    case PFIC_ITHRESDR:
        /* QK 3.1 and RM 6.5.2.5 state opposite rules for it. */
        if (value)
            refuse(p, "the priority threshold ITHRESDR");
        return;
    case PFIC_CFGR:
        if (value == 0xbeef0080)
            ask_reset(c, RESET_SOFTWARE);
        else
            nh_fault(p, "PFIC_CFGR only takes 0xbeef0080, not 0x%08x", (unsigned)value);
        return;
    case PFIC_SCTLR:
        c->sctlr = value & (SLEEPONEXIT | SLEEPDEEP | WFITOWFE | SEVONPEND);
        if (value & SETEVENT)
            core_event(c);
        if (value & SYSRESET)
            ask_reset(c, RESET_SOFTWARE);
        return;
    }
    no_register(p, "the interrupt controller", reg);
}
