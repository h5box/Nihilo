/* oscillators.c - what makes clocks: ROSC, XOSC and two PLLs (DS 8.2, 8.3 and 8.6). The RP2040 has the same. */

static uint64_t period_of(double hertz) {
    return hertz > 0 ? (uint64_t)(1e15 / hertz + 0.5) : 0;
}

static double hertz_of(uint64_t period) {
    return period ? 1e15 / (double)period : 0;
}

/* ------------------------------------------------------------------ ROSC */

enum {
    ROSC_CTRL = 0x00,
    ROSC_FREQA = 0x04,
    ROSC_FREQB = 0x08,
    ROSC_DIV = ROSC_DORMANT + 0x04,
    ROSC_PHASE = ROSC_DORMANT + 0x08,
    ROSC_STATUS = ROSC_DORMANT + 0x0c,
    ROSC_RANDOMBIT = ROSC_DORMANT + 0x10,
    ROSC_COUNT = ROSC_DORMANT + 0x14,
};
#define OSC_ENABLE 0xfabu /* in the bits 23:12 of both oscillators; the other word is DISABLE */
#define OSC_DISABLE 0xd1eu

/* DS 8.3.5: the range is the lower half of ROSC_CTRL. */
static double rosc_range(uint32_t ctrl) {
    switch (ctrl & 0xfff) {
    case 0xfa5: /* MEDIUM */
        return 4.0 / 3;
    case 0xfa7: /* HIGH */
        return 2;
    case 0xfa6: /* TOOHIGH */
        return 4;
    }
    return 1;
}

static bool rosc_on(const chip *c) {
    return c->rosc.ctrl >> 12 != OSC_DISABLE;
}

static uint32_t rosc_divider(const chip *c) {
    uint32_t n = c->rosc.div & (ROSC_DIVIDES - 1);
    return n ? n : ROSC_DIVIDES;
}

static void rosc_power(chip *c) {
    memset(&c->rosc, 0, sizeof c->rosc);
    c->rosc.ctrl = 0xaa0;
    c->rosc.freqa = ROSC_FREQA_RESET;
    c->rosc.random = ROSC_RANDOM_RESET;
    c->rosc.div = ROSC_DIV_PASS | ROSC_DIV_RESET;
    c->rosc.phase = 8;
}

static uint32_t rosc_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case ROSC_CTRL:
        return c->rosc.ctrl;
    case ROSC_FREQA:
        return c->rosc.freqa;
    case ROSC_FREQB:
        return c->rosc.freqb;
    case ROSC_RANDOM:
        return c->rosc.random;
    case ROSC_DIV:
        return c->rosc.div;
    case ROSC_PHASE:
        return c->rosc.phase;
    case ROSC_STATUS:
        return (rosc_on(c) ? BIT(31) | BIT(16) | BIT(12) : 0) | (c->rosc.bad ? BIT(24) : 0);
    }
    if (reg == ROSC_RANDOMBIT || reg == ROSC_COUNT || reg == ROSC_DORMANT) {
        nh_core_steady(p, 0);
        refuse(p, "ROSC_RANDOMBIT, ROSC_COUNT and ROSC_DORMANT");
        return 0;
    }
    return no_register(p, "ROSC", reg);
}

static void rosc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    switch (reg) {
    case ROSC_CTRL:
        value = put(c->rosc.ctrl, value, how) & 0xffffff;
        if (value >> 12 && value >> 12 != OSC_ENABLE && value >> 12 != OSC_DISABLE) {
            nh_fault(p, "ROSC_CTRL is written with 0x%06x, which neither switches it on nor off", (unsigned)value);
            c->rosc.bad = true;
            return;
        }
        if ((value & 0xfff) == 0xfa6)
            nh_fault(p, "the ring oscillator is set to TOOHIGH, at which the chip does not run (DS 8.3.5)");
        c->rosc.ctrl = value;
        break;
    case ROSC_FREQA:
        value = put(c->rosc.freqa, value, how);
        if (value >> 16 == 0x9696 && (value & 0x7777) != 0)
            refuse(p, "another drive strength of the ring oscillator (ROSC_FREQA)");
        c->rosc.freqa = value;
        break;
    case ROSC_FREQB:
        value = put(c->rosc.freqb, value, how);
        if (value >> 16 == 0x9696 && (value & 0x7777) != 0)
            refuse(p, "another drive strength of the ring oscillator (ROSC_FREQB)");
        c->rosc.freqb = value;
        break;
    case ROSC_RANDOM:
        c->rosc.random = put(c->rosc.random, value, how);
        return;
    case ROSC_DIV:
        value = put(c->rosc.div, value, how) & 0xffff;
        c->rosc.div = value - ROSC_DIV_PASS < ROSC_DIVIDES ? value : ROSC_DIV_WRONG;
        break;
    case ROSC_PHASE:
        c->rosc.phase = put(c->rosc.phase, value, how) & 0xfff;
        return;
    case ROSC_STATUS:
        if (value & BIT(24))
            c->rosc.bad = false;
        return;
    case ROSC_DORMANT:
        refuse(p, "the state DORMANT");
        return;
    default:
        no_register(p, "ROSC", reg);
        return;
    }
    clocks_update(p, c);
}

static const block_kind rosc_kind = {.read = rosc_read, .write = rosc_write};

/* ------------------------------------------------------------------ XOSC */

enum { XOSC_CTRL = 0x00, XOSC_STATUS = 0x04, XOSC_DORMANT = 0x08, XOSC_STARTUP = 0x0c };

static double crystal(nh_part *p) {
    return nh_param(p, PARAM_CRYSTAL);
}

static bool xosc_on(const chip *c) {
    return c->xosc.ctrl >> 12 == OSC_ENABLE;
}

static void xosc_power(chip *c) {
    memset(&c->xosc, 0, sizeof c->xosc);
    c->xosc.startup = 0xc4;
}

static uint32_t xosc_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case XOSC_CTRL:
        return c->xosc.ctrl;
    case XOSC_STATUS:
        return (c->xosc.stable ? BIT(31) : 0) | (xosc_on(c) ? BIT(12) : 0) | (c->xosc.ctrl & 3);
    case XOSC_STARTUP:
        return c->xosc.startup;
    case XOSC_DORMANT:
        return 0x77616b65; /* "wake", DS 8.2.8 */
    case XOSC_COUNT:
        nh_core_steady(p, 0);
        refuse(p, "XOSC_COUNT");
        return 0;
    }
    return no_register(p, "XOSC", reg);
}

/* DS 8.2.4: STABLE after so many periods, times 256, and four times that with X4. That this is long enough for
 * the crystal at hand is not checked; it takes about a millisecond. */
static void xosc_start(nh_part *p, chip *c) {
    double hertz = crystal(p);
    if (!xosc_on(c)) {
        c->xosc.stable = false;
        wait_time(c, WAIT_XOSC, NH_NEVER);
    } else if (hertz <= 0) {
        nh_fault(p, "the crystal oscillator is switched on, but the parameter `crystal` says that there is none: it "
                    "never gets stable");
    } else if (!c->xosc.stable && c->due[WAIT_XOSC] == NEVER) {
        uint32_t periods = (c->xosc.startup & 0x3fff) << (c->xosc.startup >> 20 & 1 ? 10 : 8);
        static const double lowest[] = XOSC_LOWEST, highest[] = XOSC_HIGHEST;
        uint32_t range = c->xosc.ctrl & 3;
        if (hertz < lowest[range] || hertz > highest[range])
            nh_fault(p, "FREQ_RANGE in XOSC_CTRL is for %.0f to %.0f MHz, and the crystal has %g MHz",
                     lowest[range] / 1e6, highest[range] / 1e6, hertz / 1e6);
        wait_time(c, WAIT_XOSC, c->now + (nh_time)(periods / hertz * NH_S));
    }
}

static void xosc_due(nh_part *p, chip *c, int n) {
    (void)n;
    c->xosc.stable = true;
    clocks_update(p, c);
}

static void xosc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg == XOSC_CTRL) {
        value = put(c->xosc.ctrl, value, how) & 0xffffff;
        uint32_t on = value >> 12, range = value & 0xfff;
        if ((on && on != OSC_ENABLE && on != OSC_DISABLE) || (range && range >> 2 != 0xaa0 >> 2)) {
            nh_fault(p, "XOSC_CTRL is written with 0x%06x, which the oscillator does not know", (unsigned)value);
            return;
        }
        c->xosc.ctrl = value;
        xosc_start(p, c);
        clocks_update(p, c);
    } else if (reg == XOSC_STARTUP) {
        c->xosc.startup = put(c->xosc.startup, value, how) & (BIT(20) | 0x3fff);
    } else if (reg == XOSC_DORMANT) {
        if (put(0, value, how) == 0x636f6d61)
            refuse(p, "the state DORMANT");
    } else if (reg == XOSC_COUNT) {
        refuse(p, "XOSC_COUNT");
    } else if (reg != XOSC_STATUS) {
        no_register(p, "XOSC", reg);
    }
}

static const block_kind xosc_kind = {.read = xosc_read, .write = xosc_write};

/* ------------------------------------------------------------------- PLL */

enum {
    PLL_CS = 0x00,
    PLL_PWR = 0x04,
    PLL_FBDIV = 0x08,
    PLL_PRIM = 0x0c,
    PLL_INTE = PLL_INTR + 0x04,
    PLL_INTF = PLL_INTR + 0x08,
    PLL_INTS = PLL_INTR + 0x0c,
};
#define PLL_LOCK BIT(31)
#define PLL_BYPASS BIT(8)
#define PLL_PD BIT(0)
#define PLL_POSTDIVPD BIT(3)
#define PLL_VCOPD BIT(5)
#define PLL_NAME blocks[B_PLL_SYS + n].name
/* The datasheet has no number for the time to lock; an estimate. */
#define PLL_LOCKS (50 * NH_US)

static bool pll_runs(const chip *c, int n) {
    return block_on(c, B_PLL_SYS + n) && !(c->pll[n].pwr & (PLL_PD | PLL_VCOPD));
}

static uint32_t pll_reference_divider(const pll *l) {
    uint32_t n = l->cs & 63;
    return n ? n : 1;
}

/* DS 8.6.2: FOUT = FREF / REFDIV * FBDIV / (POSTDIV1 * POSTDIV2) */
static uint64_t pll_output(const chip *c, int n) {
    const pll *l = &c->pll[n];
    uint64_t reference = c->clk.period[XOSC];
    uint32_t one = l->prim >> 16 & 7, two = l->prim >> 12 & 7;
    if (!pll_runs(c, n) || !reference)
        return 0;
    if (l->cs & PLL_BYPASS)
        return reference * pll_reference_divider(l);
    if (!l->locked || (l->pwr & PLL_POSTDIVPD) || !one || !two)
        return 0;
    return (reference * pll_reference_divider(l) * one * two + l->feedback / 2) / l->feedback;
}

/* Everything that is needed for it to lock is there, or has gone. */
static void pll_look(nh_part *p, chip *c, int n) {
    pll *l = &c->pll[n];
    double reference = hertz_of(c->clk.period[XOSC]) / pll_reference_divider(l), vco = reference * l->feedback;
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR);
    if (!pll_runs(c, n) || !reference || l->feedback < 16 || l->feedback > 320) {
        l->locked = false;
        wait_time(c, WAIT_PLL_SYS + n, NH_NEVER);
        return;
    }
    if (l->locked || c->due[WAIT_PLL_SYS + n] != NEVER)
        return;
    if (reference / error < 5e6 - 1 || vco / error < 750e6 - 1 || vco / error > 1600e6 + 1)
        nh_fault(p,
                 "%s: the reference is %.3g MHz and the VCO %.4g MHz, but at least 5 and 750 to 1600 are allowed "
                 "(DS 8.6.3)",
                 PLL_NAME, reference / 1e6, vco / 1e6);
    wait_time(c, WAIT_PLL_SYS + n, c->now + PLL_LOCKS);
}

static void pll_due(nh_part *p, chip *c, int n) {
    c->pll[n].locked = true;
    clocks_update(p, c);
}

static void pll_reset(nh_part *p, chip *c, int n) {
    (void)p;
    c->pll[n] = (pll){.cs = 1, .pwr = PLL_PD | BIT(2) | PLL_POSTDIVPD | PLL_VCOPD, .prim = 0x77000};
    wait_time(c, WAIT_PLL_SYS + n, NH_NEVER);
}

static uint32_t pll_read(nh_part *p, chip *c, int n, uint32_t reg) {
    const pll *l = &c->pll[n];
    stays(p, c, NEVER);
    switch (reg) {
    case PLL_CS:
        return l->cs | (l->locked ? PLL_LOCK : 0);
    case PLL_PWR:
        return l->pwr;
    case PLL_FBDIV:
        return l->feedback;
    case PLL_PRIM:
        return l->prim;
    case PLL_INTR:
    case PLL_INTE:
    case PLL_INTF:
    case PLL_INTS:
        return 0;
    }
    return no_register(p, PLL_NAME, reg);
}

static void pll_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    pll *l = &c->pll[n];
    switch (reg) {
    case PLL_CS:
        value = put(l->cs, value, how) & (PLL_BYPASS | 63);
        if (value != l->cs)
            l->locked = false;
        l->cs = value;
        break;
    case PLL_PWR:
        l->pwr = put(l->pwr, value, how) & (PLL_PD | BIT(2) | PLL_POSTDIVPD | PLL_VCOPD);
        break;
    case PLL_FBDIV:
        value = put(l->feedback, value, how) & 0xfff;
        if (value < 16 || value > 320)
            nh_fault(p, "%s_FBDIV_INT is %u, but 16 to 320 are allowed (DS 8.6.3)", PLL_NAME, (unsigned)value);
        if (value != l->feedback)
            l->locked = false;
        l->feedback = value;
        break;
    case PLL_PRIM:
        l->prim = put(l->prim, value, how) & 0x77000;
        break;
    case PLL_INTE:
    case PLL_INTF:
        if (value)
            refuse(p, "the interrupt of a PLL");
        return;
    case PLL_INTR:
    case PLL_INTS:
        return;
    default:
        no_register(p, PLL_NAME, reg);
        return;
    }
    clocks_update(p, c);
}

static const block_kind pll_kind = {.read = pll_read, .write = pll_write, .reset = pll_reset};
