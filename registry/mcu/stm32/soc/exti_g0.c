/* exti_g0.c - SYSCFG and the detection of edges (EXTI) of an STM32G0: RM0444 chapters 8 and 13, which
 * the citations here mean. */

enum { SYSCFG_CFGR1 = 0x00, SYSCFG_CFGR2 = 0x18, VREFBUF_CSR = 0x30, VREFBUF_CCR = 0x34, SYSCFG_ITLINE0 = 0x80 };

static void syscfg_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)c;
    (void)n; /* all zero */
}

static uint32_t syscfg_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word == SYSCFG_CFGR1)
        value = c->syscfg.cfgr1;
    else if (word == SYSCFG_CFGR2)
        value = c->syscfg.cfgr2;
    else if (word == VREFBUF_CSR)
        value = 2; /* off, and its pin at high impedance, 17.3.1 */
    else if (word >= SYSCFG_ITLINE0 && word < SYSCFG_ITLINE0 + 4 * IRQS)
        refuse(p, "who asks for an interrupt (SYSCFG_ITLINEx)");
    else if (word != VREFBUF_CCR)
        no_register(p, "SYSCFG", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void syscfg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    if (word == SYSCFG_CFGR1) {
        value = merged(c->syscfg.cfgr1, value, reg & 3, bytes);
        if (value & 3)
            refuse(p, "another memory than the flash at address 0 (MEM_MODE in SYSCFG_CFGR1)");
        if (value & (BIT(3) | BIT(4)))
            refuse(p, "PA9 and PA10 at the pins of PA11 and PA12 (PA11_RMP and PA12_RMP in SYSCFG_CFGR1)");
        if (value & (7u << 5))
            refuse(p, "the infrared output (IR_MOD in SYSCFG_CFGR1)");
        c->syscfg.cfgr1 = value & 0x00ff0100;
    } else if (word == SYSCFG_CFGR2) {
        /* No parity or ECC error, no lockup and no detector of the supply ever trips a break here. */
        c->syscfg.cfgr2 |= merged(0, value, reg & 3, bytes) & 15; /* 8.1.2: set by software, cleared by a reset */
    } else if (word == VREFBUF_CSR) {
        if (value & 1)
            refuse(p, "the internal reference voltage buffer (ENVR in VREFBUF_CSR)");
    } else {
        syscfg_read(p, c, n, reg, bytes);
    }
}

static const block_kind syscfg_kind = {.read = syscfg_read, .write = syscfg_write, .reset = syscfg_reset};

/* ------------------------------------------------------------------- EXTI */

enum {
    EXTI_RTSR = 0x00,
    EXTI_FTSR = 0x04,
    EXTI_SWIER = 0x08,
    EXTI_RPR = 0x0c,
    EXTI_FPR = 0x10,
    EXTI_EXTICR1 = 0x60,
    EXTI_EXTICR4 = 0x6c,
    EXTI_IMR = 0x80,
    EXTI_EMR = 0x84,
};
/* Table 63 for the STM32G031: lines that detect edges, the pins and the voltage detector; the others
 * only wake the chip from a Stop mode, and of these the model has line 19, of RTC. */
#define EXTI_EDGES 0x0001ffffu
#define EXTI_DIRECT 0xfff80000u /* 13.5.12 */

/* 13.5.11: eight bits for a line */
static uint32_t exti_ports(const chip *c, int line) {
    return c->syscfg.exticr[line >> 2] >> 8 * (line & 3) & 7;
}

/* The state has the pending bits of rising edges first and those of falling ones second. */
static void exti_irqs(nh_part *p, chip *c) {
    uint32_t on = (c->exti.pr[0] | c->exti.pr[1]) & c->exti.imr[0];
    irq_line(p, c, IRQ_EXTI0_1, on & 0x3);
    irq_line(p, c, IRQ_EXTI2_3, on & 0xc);
    irq_line(p, c, IRQ_EXTI4_15, on & 0xfff0);
    irq_line(p, c, IRQ_PVD, on & BIT(16));
}

/* 13.3.1: the pending bit is set only for a line whose interrupt is not masked; an event leaves none. */
static void exti_happens(nh_part *p, chip *c, int line, bool falls) {
    uint32_t bit = BIT(line);
    if (c->exti.emr[0] & bit) {
        nh_cortex_wakes(p, &arm, c);
        c->replan = true;
    }
    /* The same assumption as for the STM32G4, see exti_g4.c */
    if (line < 16 && ((c->exti.emr[0] | c->exti.imr[0]) & bit))
        adc_line(p, c, line);
    if (c->exti.imr[0] & bit & ~c->exti.pr[falls]) {
        c->exti.pr[falls] |= bit;
        exti_irqs(p, c);
    }
}

static void exti_edge(nh_part *p, chip *c, int line, bool high) {
    if ((high ? c->exti.rtsr : c->exti.ftsr)[0] >> line & 1)
        exti_happens(p, c, line, !high);
}

/* 13.3.2: a direct line keeps no flag of its own. */
/* RTC asks for something else than it did. */
static void exti_rtc(nh_part *p, chip *c, uint32_t was) {
    if (c->rtc.calls & ~was && c->exti.emr[0] & BIT(19)) {
        nh_cortex_wakes(p, &arm, c);
        c->replan = true;
    }
    irq_line(p, c, IRQ_RTC_TAMP, c->rtc.calls);
}

static bool exti_pending(const chip *c) {
    return c->exti.pr[0] || c->exti.pr[1];
}

static void exti_ports_changed(chip *c) {
    for (int n = 0; n < PORTS; n++)
        port_sort(c, n);
}

static void exti_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(&c->exti, 0, sizeof c->exti);
    memset(c->syscfg.exticr, 0, sizeof c->syscfg.exticr);
    c->exti.imr[0] = EXTI_DIRECT;
    exti_ports_changed(c);
}

static uint32_t *exti_register(chip *c, uint32_t reg) {
    if (reg >= EXTI_EXTICR1 && reg <= EXTI_EXTICR4)
        return &c->syscfg.exticr[(reg - EXTI_EXTICR1) / 4];
    switch (reg) {
    case EXTI_RTSR:
        return &c->exti.rtsr[0];
    case EXTI_FTSR:
        return &c->exti.ftsr[0];
    case EXTI_RPR:
        return &c->exti.pr[0];
    case EXTI_FPR:
        return &c->exti.pr[1];
    case EXTI_IMR:
        return &c->exti.imr[0];
    case EXTI_EMR:
        return &c->exti.emr[0];
    }
    return NULL;
}

static uint32_t exti_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    const uint32_t *from = exti_register(c, word);
    stays(p, c, NEVER);
    if (!from && word != EXTI_SWIER)
        no_register(p, "EXTI", reg);
    return from ? *from >> 8 * (reg & 3) & lanes(bytes) : 0;
}

static void exti_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u, *to = exti_register(c, word);
    bool clears = word == EXTI_RPR || word == EXTI_FPR;
    if (!to && word != EXTI_SWIER) {
        no_register(p, "EXTI", reg);
        return;
    }
    value = merged(to && !clears ? *to : 0, value, reg & 3, bytes);
    if (word == EXTI_SWIER) {
        /* 13.5.3: acts as a rising edge */
        for (uint32_t rest = value & EXTI_EDGES; rest; rest &= rest - 1)
            exti_happens(p, c, __builtin_ctz(rest), false);
    } else if (clears) {
        *to &= ~value;
    } else if (word == EXTI_IMR || word == EXTI_EMR) {
        *to = value & (EXTI_EDGES | EXTI_DIRECT);
    } else {
        *to = value & (word >= EXTI_EXTICR1 ? 0x07070707u : EXTI_EDGES);
        exti_ports_changed(c);
    }
    exti_irqs(p, c);
}

static const block_kind exti_kind = {.read = exti_read, .write = exti_write, .reset = exti_reset};
