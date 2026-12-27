/* exti_g4.c - SYSCFG (RM chapter 10) and the detection of edges (EXTI, RM chapter 15) of an STM32G4. */

static uint32_t exti_ports(const chip *c, int line) {
    return c->syscfg.exticr[line >> 2] >> 4 * (line & 3) & 15;
}

/* ----------------------------------------------------------------- SYSCFG */

static void timers_see_supply(nh_part *p, chip *c);

enum {
    SYSCFG_MEMRMP = 0x00,
    SYSCFG_CFGR1 = 0x04,
    SYSCFG_EXTICR1 = 0x08,
    SYSCFG_EXTICR4 = 0x14,
    SYSCFG_SCSR = 0x18,
    SYSCFG_CFGR2 = 0x1c,
    SYSCFG_SWPR = 0x20,
    SYSCFG_SKR = 0x24,
    VREFBUF_CSR = 0x30,
    VREFBUF_CCR = 0x34,
};

static void exti_ports_changed(nh_part *p, chip *c) {
    (void)p;
    for (int n = 0; n < PORTS; n++)
        port_sort(c, n);
}

static void syscfg_reset(nh_part *p, chip *c, int n) {
    (void)n;
    c->syscfg.cfgr1 = 0x7c000000;
    memset(c->syscfg.exticr, 0, sizeof c->syscfg.exticr);
    exti_ports_changed(p, c);
}

static uint32_t syscfg_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0, word = reg & ~3u;
    if (word == SYSCFG_CFGR1)
        value = c->syscfg.cfgr1;
    else if (word >= SYSCFG_EXTICR1 && word <= SYSCFG_EXTICR4)
        value = c->syscfg.exticr[(word - SYSCFG_EXTICR1) / 4];
    else if (word == SYSCFG_CFGR2)
        value = c->syscfg.cfgr2;
    else if (word == SYSCFG_SWPR)
        value = c->syscfg.swpr;
    else if (word == VREFBUF_CSR)
        value = 2; /* off, and its pin at high impedance, RM 23.4.1 */
    else if (word > VREFBUF_CCR)
        no_register(p, "SYSCFG", reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void syscfg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    value = merged(syscfg_read(p, c, n, word, 4), value, reg & 3, bytes);
    if (word == SYSCFG_MEMRMP) {
        if (value)
            refuse(p, "another memory than the flash at address 0 (SYSCFG_MEMRMP)");
    } else if (word == SYSCFG_CFGR1) {
        if ((value ^ 0x7c000000) & 0xfc000000)
            refuse(p, "an interrupt of the floating point unit (FPU_IE in SYSCFG_CFGR1)");
        c->syscfg.cfgr1 = value & 0xfcff0300;
    } else if (word >= SYSCFG_EXTICR1 && word <= SYSCFG_EXTICR4) {
        c->syscfg.exticr[(word - SYSCFG_EXTICR1) / 4] = value & 0xffff;
        exti_ports_changed(p, c);
    } else if (word == SYSCFG_CFGR2) {
        /* No parity or ECC error and no lockup ever trips a break here; the detector of the supply does (PVDL). */
        c->syscfg.cfgr2 |= value & 15; /* RM 10.2.8: set by software, cleared by a reset */
        timers_see_supply(p, c);
    } else if (word == SYSCFG_SWPR) {
        if (value & ~c->syscfg.swpr)
            refuse(p, "write protection of the CCM SRAM (SYSCFG_SWPR)");
    } else if (word == VREFBUF_CSR) {
        if (value & 1)
            refuse(p, "the internal reference voltage buffer (ENVR in VREFBUF_CSR)");
    } else if (word == SYSCFG_SCSR || word == SYSCFG_SKR) {
        refuse(p, "erasing the CCM SRAM (SYSCFG_SCSR)");
    } else {
        no_register(p, "SYSCFG", reg);
    }
}

static const block_kind syscfg_kind = {.read = syscfg_read, .write = syscfg_write, .reset = syscfg_reset};

/* ------------------------------------------------------------------- EXTI */

enum { EXTI_IMR = 0x00, EXTI_EMR = 0x04, EXTI_RTSR = 0x08, EXTI_FTSR = 0x0c, EXTI_SWIER = 0x10, EXTI_PR = 0x14 };
/* RM table 101: lines that detect edges; those of the
 * others that wake the chip from a Stop mode do so in blocks that are refused there. The G431 has the comparators 1 to
 * 4 (lines 21, 22, 29 and 30), the G474 also 5 to 7 (31 to 33). */
#ifdef CHIP_IS_BIG
#define IRQ_COMP4 IRQ_COMP4_5_6
static const uint32_t exti_edges[2] = {0xe07bffff, 0x00000303};
#else
static const uint32_t exti_edges[2] = {0x607bffff, 0x00000300};
#endif
static const uint32_t exti_direct[2] = {0x1f840000, 0x00000c3c};

/* RM table 100, by line */
static int exti_irq(int line) {
    if (line <= 4)
        return IRQ_EXTI0 + line;
    if (line <= 15)
        return line <= 9 ? IRQ_EXTI9_5 : IRQ_EXTI15_10;
    switch (line) {
    case 16:
    case 40:
    case 41:
        return IRQ_PVD_PVM;
    case 17:
        return IRQ_RTC_ALARM;
    case 19:
        return IRQ_RTC_TAMP;
    case 20:
        return IRQ_RTC_WKUP;
    case 21:
    case 22:
    case 29:
        return IRQ_COMP1_2_3;
#ifdef CHIP_IS_BIG
    case 33:
        return IRQ_COMP7;
#endif
    default:
        return IRQ_COMP4;
    }
}

/* Lines that ask for an interrupt, and all lines that share theirs with them */
static void exti_irqs(nh_part *p, chip *c) {
    uint64_t on = 0, served = 0;
    for (int line = 0; line < 64; line++) {
        if (!(exti_edges[line >> 5] >> (line & 31) & 1))
            continue;
        uint64_t bit = 1ull << line;
        served |= bit;
        if (c->exti.pr[line >> 5] & c->exti.imr[line >> 5] & BIT(line & 31))
            on |= bit;
    }
    while (served) {
        int irq = exti_irq(__builtin_ctzll(served));
        bool asks = false;
        for (uint64_t rest = served; rest; rest &= rest - 1) {
            int line = __builtin_ctzll(rest);
            if (exti_irq(line) != irq)
                continue;
            served &= ~(1ull << line);
            asks |= on >> line & 1;
        }
        irq_line(p, c, irq, asks);
    }
}

/* RM 15.3.6: the pending bit is set only for a line whose interrupt is not masked; an event leaves
 * none. */
static void exti_happens(nh_part *p, chip *c, int line) {
    int n = line >> 5;
    uint32_t bit = BIT(line & 31);
    if (c->exti.emr[n] & bit) {
        nh_cortex_wakes(p, &arm, c);
        c->replan = true;
    }
    /* RM figure 35 shows no mask before the other peripherals; that one of the two has to be open is an
     * assumption, which holds for whoever follows ST's examples. */
    if (line < 16 && ((c->exti.emr[n] | c->exti.imr[n]) & bit))
        adc_line(p, c, line), dac_line(p, c, line);
    if (c->exti.imr[n] & bit && !(c->exti.pr[n] & bit)) {
        c->exti.pr[n] |= bit;
        exti_irqs(p, c);
    }
}

static void exti_edge(nh_part *p, chip *c, int line, bool high) {
    const uint32_t *edges = high ? c->exti.rtsr : c->exti.ftsr;
    if (edges[line >> 5] >> (line & 31) & 1)
        exti_happens(p, c, line);
}

/* RTC asks for something else than it did. */
static void exti_rtc(nh_part *p, chip *c, uint32_t was) {
    uint32_t is = c->rtc.calls;
    if ((is ^ was) & WUTF)
        exti_edge(p, c, 20, is & WUTF);
    if (!(is & RINGS) != !(was & RINGS))
        exti_edge(p, c, 17, is & RINGS);
}

static bool exti_pending(const chip *c) {
    return c->exti.pr[0] || c->exti.pr[1];
}

static void exti_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(&c->exti, 0, sizeof c->exti);
    memcpy(c->exti.imr, exti_direct, sizeof exti_direct);
}

static uint32_t exti_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    int half = reg >= 0x20;
    if (reg >= 0x38 || bytes != 4 || (reg & 0x1f) > EXTI_PR) {
        no_register(p, "EXTI", reg);
        return 0;
    }
    stays(p, c, NEVER);
    switch (reg & 0x1f) {
    case EXTI_IMR:
        return c->exti.imr[half];
    case EXTI_EMR:
        return c->exti.emr[half];
    case EXTI_RTSR:
        return c->exti.rtsr[half];
    case EXTI_FTSR:
        return c->exti.ftsr[half];
    case EXTI_SWIER:
        return c->exti.pr[half];
    default:
        return c->exti.pr[half];
    }
}

static void exti_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    int half = reg >= 0x20;
    if (reg >= 0x38 || bytes != 4) {
        no_register(p, "EXTI", reg);
        return;
    }
    switch (reg & 0x1f) {
    case EXTI_IMR:
        c->exti.imr[half] = value & (exti_edges[half] | exti_direct[half]);
        break;
    case EXTI_EMR:
        c->exti.emr[half] = value & (exti_edges[half] | exti_direct[half]);
        break;
    case EXTI_RTSR:
        c->exti.rtsr[half] = value & exti_edges[half];
        exti_ports_changed(p, c);
        break;
    case EXTI_FTSR:
        c->exti.ftsr[half] = value & exti_edges[half];
        exti_ports_changed(p, c);
        break;
    case EXTI_SWIER:
        for (uint32_t rest = value & exti_edges[half]; rest; rest &= rest - 1)
            exti_happens(p, c, 32 * half + __builtin_ctz(rest));
        break;
    case EXTI_PR:
        c->exti.pr[half] &= ~value;
        break;
    default:
        no_register(p, "EXTI", reg);
        return;
    }
    exti_irqs(p, c);
}

static const block_kind exti_kind = {.read = exti_read, .write = exti_write, .reset = exti_reset};
