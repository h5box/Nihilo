/* core.c - what surrounds the instructions: CSRs, interrupts, sleep (TRM chapters 1 and 8). */

#define MIE BIT(3)
#define MPIE BIT(7)
#define MPP (3u << 11)

/* TRM 1.5.3.1: the controller takes 4 cycles. That the core takes 4 more to get to the vector is an
 * estimate. */
enum { ENTRY = 8 };

/* Interrupt matrix, offsets / 4 */
enum {
    MATRIX_STATUS = 0xf8 / 4, /* two words */
    MATRIX_ENABLE = 0x104 / 4,
    MATRIX_TYPE,
    MATRIX_CLEAR,
    MATRIX_PENDING,
    MATRIX_PRIORITY, /* of interrupt 0, and so on */
    MATRIX_THRESHOLD = 0x194 / 4,
};

/* ------------------------------------------------------------- interrupts */

/* TRM 1.5.2: interrupts that are enabled, ask, and have a priority that counts */
static uint32_t irq_pending(const chip *c) {
    uint32_t type = c->matrix[MATRIX_TYPE], set = 0;
    uint32_t ask = ((c->lines & ~type) | (c->latched & type)) & c->matrix[MATRIX_ENABLE] & ~1u;
    for (; ask; ask &= ask - 1) {
        int n = __builtin_ctz(ask);
        uint32_t priority = c->matrix[MATRIX_PRIORITY + n];
        if (priority && priority >= c->matrix[MATRIX_THRESHOLD])
            set |= BIT(n);
    }
    return set;
}

/* The highest priority first, then the lowest number. 0 if there is none. */
static int irq_first(const chip *c) {
    int best = 0;
    for (uint32_t set = irq_pending(c); set; set &= set - 1) {
        int n = __builtin_ctz(set);
        if (!best || c->matrix[MATRIX_PRIORITY + n] > c->matrix[MATRIX_PRIORITY + best])
            best = n;
    }
    return best;
}

/* Has the core looked after once the present callback allows it. An interrupt that is switched
 * off for the moment ends WFI all the same (RISC-V privileged architecture 1.10, 3.2.3). */
static void core_check(chip *c) {
    if (c->sleep != HALTED && (c->mstatus & MIE || c->sleep) && irq_pending(c))
        wait_for(c, WAIT_CORE, c->now);
}

static void matrix_changed(chip *c) {
    uint32_t lines = 0;
    for (uint64_t set = c->sources; set; set &= set - 1)
        lines |= BIT(c->matrix[__builtin_ctzll(set)] & 31);
    c->latched |= lines & ~c->lines;
    c->lines = lines;
    core_check(c);
}

/* The request of a peripheral */
static void source(chip *c, int n, bool on) {
    if (on == ((c->sources & BIT64(n)) != 0))
        return;
    c->sources ^= BIT64(n);
    matrix_changed(c);
}

static const reg matrix_regs[] = {
    {0, SOURCES, PLAIN, 0, 31, "INTERRUPT_CORE0_..._MAP_REG"},
    {MATRIX_STATUS, 2, SHOWN, 0, 0, "INTERRUPT_CORE0_INTR_STATUS_REG"},
    {0x100 / 4, 1, PLAIN, 1, 0, "INTERRUPT_CORE0_CLOCK_GATE_REG"},
    {MATRIX_ENABLE, 1, PLAIN, 0, ~0u, "INTERRUPT_CORE0_CPU_INT_ENABLE_REG"},
    {MATRIX_TYPE, 1, PLAIN, 0, ~0u, "INTERRUPT_CORE0_CPU_INT_TYPE_REG"},
    {MATRIX_CLEAR, 1, ACTS, 0, ~0u, "INTERRUPT_CORE0_CPU_INT_CLEAR_REG"},
    {MATRIX_PENDING, 1, SHOWN, 0, 0, "INTERRUPT_CORE0_CPU_INT_EIP_STATUS_REG"},
    {MATRIX_PRIORITY, 32, PLAIN, 0, 15, "INTERRUPT_CORE0_CPU_INT_PRI_n_REG"},
    {MATRIX_THRESHOLD, 1, PLAIN, 0, 15, "INTERRUPT_CORE0_CPU_INT_THRESH_REG"},
};

static uint32_t matrix_reads(const chip *c, uint32_t at) {
    if (at == MATRIX_STATUS)
        return (uint32_t)c->sources;
    if (at == MATRIX_STATUS + 1)
        return (uint32_t)(c->sources >> 32);
    return irq_pending(c);
}

static void matrix_wrote(chip *c, uint32_t at, uint32_t value) {
    if (at == MATRIX_CLEAR)
        c->latched &= ~value;
    matrix_changed(c);
}

/* ------------------------------------------------------------------ traps */

static void enter(nh_part *p, chip *c, int entry, uint32_t cause) {
    rom_left(c);
    c->mepc = c->cpu.pc;
    c->mcause = cause;
    c->mstatus = MPP | (c->mstatus & MIE ? MPIE : 0);
    c->cpu.pc = (c->mtvec & ~0xffu) + 4 * (uint32_t)entry;
    nh_core_resume(p, ENTRY * c->period);
}

static void trap(nh_part *p, chip *c, uint32_t cause, uint32_t value) {
    c->mtval = value;
    enter(p, c, 0, cause);
}

/* The only place that changes what the core does next. It runs in callbacks in which the
 * registers of the core are up to date, see nh_cpu.h. */
static void core_look(nh_part *p, chip *c) {
    if (c->reset_wanted) {
        chip_reset(p, c, c->reset_wanted);
        return;
    }
    if (c->dozing) {
        sleep_begin(p, c);
        return;
    }
    if (c->sleep == HALTED)
        return;
    int n = irq_first(c);
    if (!n || (!(c->mstatus & MIE) && !c->sleep))
        return;
    if (c->sleep) {
        c->sleep = AWAKE;
        c->counted_at = c->now; /* the count of cycles stands still in WFI */
        supply_current(p, c);
    }
    if (c->mstatus & MIE)
        enter(p, c, n, BIT(31) | (uint32_t)n);
    else
        nh_core_resume(p, 0);
}

static uint32_t cycles(const chip *c) {
    bool on = (c->mpcer & 1) && (c->mpcmr & 1) && !c->sleep;
    return c->mpccr + (on ? (uint32_t)((c->now - c->counted_at) / c->period) : 0);
}

/* A new length of the cycles. */
static void set_clock(nh_part *p, chip *c, nh_time period) {
    if (period == c->period)
        return;
    c->mpccr = c->period ? cycles(c) : 0;
    c->counted_at = c->now;
    c->period = period;
    /* No wait states: from the SRAM there are none (TRM 3.3.2), and none from the cache. */
    nh_core_clock(p, period * 1000, 0);
    nh_core_cache(p, &c->cache, sizeof c->cache, line_cycles(c));
    supply_current(p, c);
}

enum { ROM_RADIO = 0x400015b0, ROM_RADIO_END = 0x40001b2c }; /* and the analog registers among them */

/* The program jumped to where nothing can be executed. */
static void rom_refuses(nh_part *p, uint32_t at) {
    enum { ROM = 0x40000000, ROM_END = 0x40060000 }; /* TRM table 3-2, by the bus of instructions */
    enum { NAMED = sizeof rom_names / sizeof rom_names[0] };
    uint32_t n = (at - ROM_FIRST) / 4;
    if (at < ROM || at >= ROM_END)
        nh_fault(p, "the program ran to 0x%08x, where there is no code", (unsigned)at);
    else if (at >= ROM_FIRST && at % 4 == 0 && n < NAMED && rom_names[n])
        nh_fault(
            p,
            "%s() of the ROM, at 0x%08x, is not modelled: call a function of your own instead, under another name, or "
            "switch off the option of the library that uses it",
            rom_names[n], (unsigned)at);
    else if (at >= ROM_RADIO && at < ROM_RADIO_END)
        nh_fault(p, "the program calls the ROM at 0x%08x, a function for the radio, which is not modelled",
                 (unsigned)at);
    else
        nh_fault(p, "the program ran to 0x%08x in the ROM, where no function begins that ESP-IDF knows", (unsigned)at);
}

static void complain(nh_part *p, const chip *c, nh_cpu_event event, uint32_t arg) {
    unsigned pc = c->cpu.pc;
    if (event == NH_CPU_ILLEGAL)
        nh_fault(p, "illegal instruction 0x%08x at 0x%08x", (unsigned)arg, pc);
    else if (event == NH_CPU_BAD_FETCH)
        rom_refuses(p, arg);
    else if (event == NH_CPU_LOAD_MISALIGNED || event == NH_CPU_STORE_MISALIGNED)
        nh_fault(p, "access to 0x%08x, which is not aligned, at 0x%08x", (unsigned)arg, pc);
}

void esp32c3_event(nh_part *p, void *state, nh_cpu_event event, uint32_t arg) {
    /* TRM register 1.10. What a real chip was asked for is as it said: where no code is it finds an instruction that is
     * none, all zeros. `values` is the instruction in its long form. */
    static const uint8_t causes[] = {
        [NH_CPU_ECALL] = 11,          [NH_CPU_EBREAK] = 3,           [NH_CPU_ILLEGAL] = 2,
        [NH_CPU_LOAD_MISALIGNED] = 4, [NH_CPU_STORE_MISALIGNED] = 6, [NH_CPU_BAD_FETCH] = 2,
    };
    static const uint32_t values[] = {[NH_CPU_ECALL] = 0x73, [NH_CPU_EBREAK] = 0x100073, [NH_CPU_BAD_FETCH] = 0};
    chip *c = state;
    begin(p, c);
    if (event == NH_CPU_WFI) {
        if (irq_pending(c)) {
            nh_core_passes(p);
        } else {
            c->mpccr = cycles(c);
            c->sleep = IN_WFI;
            c->cpu.asleep = 1;
            supply_current(p, c);
        }
    } else if (event == NH_CPU_MRET) {
        c->cpu.pc = c->mepc & ~1u;
        c->mstatus = MPP | (c->mstatus & MPIE ? MIE : 0);
    } else if (event != NH_CPU_BAD_FETCH || !rom_called(p, c, arg)) {
        complain(p, c, event, arg);
        trap(p, c, causes[event],
             event == NH_CPU_EBREAK || event == NH_CPU_ECALL || event == NH_CPU_BAD_FETCH ? values[event] : arg);
    }
    core_check(c);
    settle(p, c);
}

/* ------------------------------------------------------------------- CSRs */

/* The guards of the core, which stop a program at an access: 16 entries of the PMP and 8 triggers. They hold what is
 * written, by the RISC-V specifications of privileged code and, 0.13, of debugging. No access is compared with them,
 * and that is said once a program sets one. */
enum {
    PMP_LOCKED = 0x80,
    PMP_TOR = 0x08,
    PMP_KIND = 0x18,
    PMP_HAS = 0x9f,
    TRIGGER_CAN = 0x7cf,
    TRIGGER_KIND = 2u << 28
};

static void guards_reset(chip *c) {
    memset(c->pmpcfg, 0, sizeof c->pmpcfg);
    memset(c->pmpaddr, 0, sizeof c->pmpaddr);
    memset(c->tdata1, 0, sizeof c->tdata1);
    memset(c->tdata2, 0, sizeof c->tdata2);
    c->tselect = c->tcontrol = 0;
}
static uint32_t pmp_entry(const chip *c, int n) {
    return n < 16 ? c->pmpcfg[n / 4] >> 8 * (n % 4) & 0xff : 0;
}

/* Where a CSR of a guard lies, or NULL. `can` leaves out what is locked until the next reset. */
static uint32_t *guard(chip *c, int csr, uint32_t *can) {
    uint32_t trigger = c->tselect;
    if (csr >= 0x3a0 && csr < 0x3a4) {
        for (int i = 0; i < 4; i++)
            if (pmp_entry(c, 4 * (csr - 0x3a0) + i) & PMP_LOCKED)
                *can &= ~(0xffu << 8 * i);
        *can &= PMP_HAS * 0x01010101u;
        return &c->pmpcfg[csr - 0x3a0];
    }
    if (csr >= 0x3b0 && csr < 0x3c0) {
        int n = csr - 0x3b0;
        uint32_t next = pmp_entry(c, n + 1);
        if (pmp_entry(c, n) & PMP_LOCKED || (next & PMP_LOCKED && (next & PMP_KIND) == PMP_TOR))
            *can = 0;
        return &c->pmpaddr[n];
    }
    *can = csr == 0x7a0 ? 7 : csr == 0x7a1 ? TRIGGER_CAN : csr == 0x7a5 ? 0x88 : ~0u;
    return csr == 0x7a0   ? &c->tselect
           : csr == 0x7a1 ? &c->tdata1[trigger]
           : csr == 0x7a2 ? &c->tdata2[trigger]
           : csr == 0x7a5 ? &c->tcontrol
                          : NULL;
}

static uint32_t guard_csr(nh_part *p, int csr, uint32_t *at, uint32_t can, nh_csr_op op, uint32_t value, bool write) {
    uint32_t held = *at, old = held | (csr == 0x7a1 ? TRIGGER_KIND : 0);
    if (!write)
        return old;
    value = op == NH_CSR_SET ? old | value : op == NH_CSR_CLEAR ? old & ~value : value;
    *at = (held & ~can) | (value & can);
    if (csr < 0x3b0 && *at & PMP_KIND * 0x01010101u)
        nh_note_once(p, "the program protects memory (PMP): an access that a real chip would stop goes on here");
    if (csr == 0x7a1 && *at & 7)
        nh_note_once(p, "the program sets a trigger of the core (tdata1): nothing is stopped by it here");
    return old;
}

/* TRM 1.4.1 */
uint32_t esp32c3_csr(nh_part *p, void *state, int csr, nh_csr_op op, uint32_t value, bool write) {
    chip *c = state;
    uint32_t *at = NULL, constant = 0, can = ~0u, *stops = guard(c, csr, &can);
    if (stops)
        return guard_csr(p, csr, stops, can, op, value, write);
    can = ~0u;
    switch (csr) {
    case 0x300: /* only what machine mode needs: programs in user mode are refused */
        at = &c->mstatus;
        can = MIE | MPIE | MPP;
        break;
    case 0x301:
        constant = 0x40101104; /* RV32IMC, machine and user mode */
        write = false;
        break;
    case 0x305:
        at = &c->mtvec;
        can = ~0xffu;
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
    case 0x343:
        at = &c->mtval;
        break;
    case 0x7e0: /* events that are counted: cycles alone are known here */
        at = &c->mpcer;
        can = 1;
        break;
    case 0x7e1:
        at = &c->mpcmr;
        can = 3;
        break;
    case 0x7e2:
        at = &c->mpccr;
        break;
    case 0xf11: /* the numbers of the maker, as Espressif's emulator gives them */
        constant = 0x612;
        break;
    case 0xf12:
        constant = 0x80000001;
        break;
    case 0xf13:
        constant = 1;
        break;
    case 0xf14:
        break;
    default:
        nh_fault(p, "CSR 0x%03x is not modelled", (unsigned)csr);
        return 0;
    }
    if (csr >> 4 == 0x7e) {
        c->now = nh_now(p);
        c->mpccr = cycles(c);
        c->counted_at = c->now - (c->now - c->counted_at) % c->period;
    }
    uint32_t old = at ? *at : constant;
    if (!write)
        return old;
    if (!at) {
        nh_fault(p, "CSR 0x%03x is read-only (TRM 1.4.1)", (unsigned)csr);
        return old;
    }
    value = op == NH_CSR_SET ? old | value : op == NH_CSR_CLEAR ? old & ~value : value;
    if (csr == 0x300 && (value & MPP) != MPP)
        refuse(p, "user mode (MPP in mstatus)");
    if (csr == 0x7e0 && value & ~1u)
        refuse(p, "counting anything else than cycles (mpcer)");
    *at = csr == 0x300 ? (value & can) | MPP : csr == 0x305 ? (value & can) | 1 : value & can;
    if (csr == 0x300 && (*at & MIE) && irq_pending(c)) {
        begin(p, c);
        core_check(c);
        finish(p, c);
    }
    return old;
}
