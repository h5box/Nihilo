/* clock.c - what makes clocks and divides them: ROSC, XOSC, two PLLs, the clock generators with their
 * frequency counter (DS 8.1 to 8.6), and the generators of ticks (DS 8.5).
 *
 * Switches and dividers act at once; the few cycles that they take are left out. */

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
    ROSC_RANDOM = 0x0c,
    ROSC_DORMANT = 0x10,
    ROSC_DIV = 0x14,
    ROSC_PHASE = 0x18,
    ROSC_STATUS = 0x1c,
    ROSC_RANDOMBIT = 0x20,
    ROSC_COUNT = 0x24,
};
#define OSC_ENABLE 0xfabu /* in the bits 23:12 of both oscillators; the other word is DISABLE */
#define OSC_DISABLE 0xd1eu
/* DS 8.3.1: 11 MHz with the divider at 8, which it is after a reset; the range is LOW then. */
#define ROSC_HERTZ (8 * 11e6)
#define ROSC_FREQA_RESET 0x88u
#define ROSC_RANDOM_RESET 0x3f04b16du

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
    uint32_t n = c->rosc.div & 0xff;
    return n ? n : 256;
}

static void rosc_power(chip *c) {
    memset(&c->rosc, 0, sizeof c->rosc);
    c->rosc.ctrl = 0xaa0;
    c->rosc.freqa = ROSC_FREQA_RESET;
    c->rosc.random = ROSC_RANDOM_RESET;
    c->rosc.div = 0xaa08;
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
        /* DS 8.3.10: anything but 0xaa00 + n makes it divide by 256. */
        c->rosc.div = value >> 8 == 0xaa ? value : 0xaa00;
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

enum { XOSC_CTRL = 0x00, XOSC_STATUS = 0x04, XOSC_DORMANT = 0x08, XOSC_STARTUP = 0x0c, XOSC_COUNT = 0x10 };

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
        static const double lowest[] = {1e6, 10e6, 25e6, 40e6}, highest[] = {15e6, 30e6, 60e6, 100e6};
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
    PLL_INTR = 0x10,
    PLL_INTE = 0x14,
    PLL_INTF = 0x18,
    PLL_INTS = 0x1c,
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

/* ------------------------------------------------------------ generators */

enum {
    CLK_CTRL = 0,
    CLK_DIV = 4,
    CLK_SELECTED = 8,
    CLK_DFTCLK = 0x78,
    CLK_RESUS_CTRL = 0x84,
    CLK_RESUS_STATUS = 0x88,
    FC0_REF_KHZ = 0x8c,
    FC0_MIN_KHZ = 0x90,
    FC0_MAX_KHZ = 0x94,
    FC0_DELAY = 0x98,
    FC0_INTERVAL = 0x9c,
    FC0_SRC = 0xa0,
    FC0_STATUS = 0xa4,
    FC0_RESULT = 0xa8,
    WAKE_EN0 = 0xac,
    WAKE_EN1 = 0xb0,
    SLEEP_EN0 = 0xb4,
    SLEEP_EN1 = 0xb8,
    ENABLED0 = 0xbc,
    ENABLED1 = 0xc0,
    CLK_INTR = 0xc4,
    CLK_INTE = 0xc8,
    CLK_INTF = 0xcc,
    CLK_INTS = 0xd0,
};
#define CLK_ENABLE BIT(11)
#define CLK_KILL BIT(10)
#define CLK_ENABLED BIT(28)
#define CLOCKS_KNOWN 0x7fffffffu /* of WAKE_EN1 */

static const char *const generator_names[GENERATORS] = {"CLK_GPOUT0", "CLK_GPOUT1", "CLK_GPOUT2", "CLK_GPOUT3",
                                                        "CLK_REF",    "CLK_SYS",    "CLK_PERI",   "CLK_HSTX",
                                                        "CLK_USB",    "CLK_ADC"};

/* What AUXSRC chooses, DS 8.1.7. GPIN stands for all that nobody provides here. */
static int auxiliary(int generator, uint32_t ctrl) {
    static const uint8_t outputs[16] = {PLL_SYS, GPIN,    GPIN,    PLL_USB, GPIN,     ROSC,     XOSC, LPOSC,
                                        CLK_SYS, CLK_USB, CLK_ADC, CLK_REF, CLK_PERI, CLK_HSTX, GPIN, GPIN};
    static const uint8_t others[][8] = {
        {PLL_USB, GPIN, GPIN, GPIN},                            /* CLK_REF */
        {PLL_SYS, PLL_USB, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN}, /* CLK_SYS */
        {CLK_SYS, PLL_SYS, PLL_USB, ROSC, XOSC, GPIN, GPIN, GPIN},
        {CLK_SYS, PLL_SYS, PLL_USB, GPIN, GPIN, GPIN, GPIN, GPIN},
        {PLL_USB, PLL_SYS, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN},
        {PLL_USB, PLL_SYS, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN},
    };
    if (generator <= GPOUT3)
        return outputs[ctrl >> 5 & 15];
    return others[generator - CLK_REF][ctrl >> 5 & (generator == CLK_REF ? 3 : 7)];
}

/* The two that switch without a glitch, and what SRC chooses */
static int chosen(const chip *c, int generator, uint32_t from) {
    if (from == 1)
        return auxiliary(generator, c->clk.ctrl[generator]);
    return generator == CLK_SYS ? CLK_REF : from == 0 ? ROSC : from == 2 ? XOSC : LPOSC;
}

static bool glitchless(int generator) {
    return generator == CLK_REF || generator == CLK_SYS;
}

/* DS 8.1.7: the bits of the divider that exist; 0 in the whole part is one more than fits. */
static uint32_t divider_bits(int generator) {
    switch (generator) {
    case CLK_REF:
        return 0x00ff0000;
    case CLK_PERI:
    case CLK_HSTX:
        return 0x00030000;
    case CLK_USB:
    case CLK_ADC:
        return 0x000f0000;
    }
    return ~0u;
}

static uint64_t divided(uint64_t period, uint32_t div, uint32_t bits) {
    uint64_t whole = div >> 16 ? div >> 16 : (bits >> 16) + 1;
    return period * whole + (period * (div & 0xffff) >> 16);
}

/* A switch only leaves a clock for one that runs. */
static void switch_look(nh_part *p, chip *c, int generator, uint8_t *stands) {
    uint32_t wants = c->clk.ctrl[generator] & (generator == CLK_REF ? 3 : 1);
    if (wants == *stands)
        return;
    if (!c->clk.period[chosen(c, generator, wants)])
        nh_fault(p, "%s is switched to a clock that does not run (SRC = %u): it never gets there",
                 generator_names[generator], (unsigned)wants);
    else
        *stands = (uint8_t)wants;
}

static void generate(chip *c, int generator, int source) {
    uint32_t ctrl = c->clk.ctrl[generator];
    bool on = (glitchless(generator) || (ctrl & CLK_ENABLE)) && !(ctrl & CLK_KILL);
    c->clk.period[generator] = on ? divided(c->clk.period[source], c->clk.div[generator], divider_bits(generator)) : 0;
}

/* DS table 573 and 14.9. That of the crystal is allowed for: `error` */
static void clocks_check(nh_part *p, const chip *c, double error) {
    static const uint8_t which[] = {CLK_SYS, CLK_PERI, CLK_HSTX, CLK_USB, CLK_ADC};
    static const double most[] = {150e6, 150e6, 150e6, 48e6, 48e6};
    for (int i = 0; i < 5; i++) {
        double hertz = hertz_of(c->clk.period[which[i]]) / error;
        if (hertz > most[i] + 1e3)
            nh_fault(p, "%s runs at %.4g MHz, but %.0f MHz are the limit (DS table 573)", generator_names[which[i]],
                     hertz / 1e6, most[i] / 1e6);
    }
}

/* What a line of the cache costs that has to come from the flash, in cycles of clk_sys, as the ROM leaves
 * the interface: command EBh, a byte on one wire, then address, mode, four dummy clocks and 8 bytes on four, at
 * a third of clk_sys. That lines in a row follow each other without a new command is left out: such
 * code is faster on the chip. */
#define FLASH_LINE (3 * (8 + 6 + 2 + 4 + 16))

/* Brings all clocks in line with the registers and the oscillators. */
static void clocks_update(nh_part *p, chip *c) {
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR), ring = 1 + nh_stimulus(p, STIM_ROSC_ERROR);
    uint64_t *period = c->clk.period;
    period[ROSC] = rosc_on(c) ? period_of(ROSC_HERTZ * ring * rosc_range(c->rosc.ctrl) / rosc_divider(c)) : 0;
    period[XOSC] = c->xosc.stable ? period_of(crystal(p) * error) : 0;
    period[LPOSC] = period_of(32768); /* DS 8.4: how far it is off is left out */
    for (int n = 0; n < 2; n++) {
        pll_look(p, c, n);
        period[PLL_SYS + n] = pll_output(c, n);
    }
    switch_look(p, c, CLK_REF, &c->clk.ref_from);
    generate(c, CLK_REF, chosen(c, CLK_REF, c->clk.ref_from));
    switch_look(p, c, CLK_SYS, &c->clk.sys_from);
    generate(c, CLK_SYS, chosen(c, CLK_SYS, c->clk.sys_from));
    if (!period[CLK_SYS])
        nh_fault(p, "clk_sys stands still: what it is made from has been switched off");
    for (int g = CLK_PERI; g < GENERATORS; g++)
        generate(c, g, auxiliary(g, c->clk.ctrl[g]));
    for (int g = GPOUT0; g <= GPOUT3; g++)
        generate(c, g, auxiliary(g, c->clk.ctrl[g]));
    clocks_check(p, c, error);
    if (period[CLK_SYS] != c->clocked_with) {
        c->clocked_with = period[CLK_SYS];
        nh_cortex_clock(p, c, period[CLK_SYS], 0);
        nh_core_cache(p, &c->lines, sizeof c->lines, FLASH_LINE);
        c->cycle = nh_cortex_cycle(p, c);
    }
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->clock)
            blocks[n].kind->clock(p, c, blocks[n].n);
    supply_current(p, c);
    c->replan = true;
}

/* ----------------------------------------------- the frequency counter */

#define FC0_RUNNING BIT(8)
#define FC0_DONE BIT(4)
#define FC0_DIED BIT(28)

static uint64_t counted_clock(const chip *c) {
    static const uint8_t from[] = {NO_CLOCK, PLL_SYS, PLL_USB,  ROSC,    ROSC,    XOSC,     GPIN, GPIN,
                                   CLK_REF,  CLK_SYS, CLK_PERI, CLK_USB, CLK_ADC, CLK_HSTX, LPOSC};
    uint32_t source = c->clk.source;
    int which = source < sizeof from ? from[source] : NO_CLOCK;
    return c->clk.period[which];
}

/* DS 8.1.5.2: the interval is 0.98 us times a power of two, told by FC0_REF_KHZ from clk_ref. */
static double counter_interval(const chip *c) {
    double told = c->clk.reference * 1e3, true_ = hertz_of(c->clk.period[CLK_REF]);
    return true_ > 0 ? 0.98e-6 * (double)(1u << c->clk.interval) * told / true_ : 0;
}

static void counter_start(nh_part *p, chip *c) {
    double lasts = counter_interval(c);
    c->clk.status = 0;
    if (!c->clk.source)
        return;
    if (c->clk.source == 6 || c->clk.source == 7)
        refuse(p, "a clock that comes in at a pin (GPIN0, GPIN1)");
    if (lasts <= 0) {
        nh_fault(p, "the frequency counter is started without FC0_REF_KHZ or without clk_ref");
        return;
    }
    c->clk.status = FC0_RUNNING;
    wait_time(c, WAIT_COUNTER, c->now + (nh_time)(lasts * NH_S));
}

static void counter_due(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    double edges = (double)(uint64_t)(hertz_of(counted_clock(c)) * counter_interval(c));
    double khz = edges / (0.98e-3 * (double)(1u << c->clk.interval));
    c->clk.result = (uint32_t)(khz * 32);
    uint32_t whole = c->clk.result >> 5;
    bool fast = whole > c->clk.most, slow = whole < c->clk.least;
    c->clk.status = FC0_DONE | (edges < 1 ? FC0_DIED : 0) | (fast ? BIT(24) : 0) | (slow ? BIT(20) : 0) |
                    (fast || slow ? BIT(16) : BIT(0));
}

/* -------------------------------------------------- registers of CLOCKS */

static void clocks_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    memset(&c->clk, 0, sizeof c->clk);
    for (int g = 0; g < GENERATORS; g++)
        c->clk.div[g] = BIT(16);
    c->clk.ctrl[CLK_SYS] = 0x41; /* DS 8.1.1: from stepping A3 on it starts with the ring oscillator itself */
    c->clk.sys_from = 1;
    c->clk.wake[0] = c->clk.sleep[0] = ~0u;
    c->clk.wake[1] = c->clk.sleep[1] = CLOCKS_KNOWN;
    c->clk.delay = 1;
    c->clk.interval = 8;
    c->clk.most = 0x1ffffff;
}

static uint32_t clocks_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    uint32_t g = reg / 12;
    if (g < GENERATORS) {
        if (reg % 12 == CLK_CTRL)
            return c->clk.ctrl[g] | (!glitchless((int)g) && (c->clk.ctrl[g] & CLK_ENABLE) ? CLK_ENABLED : 0);
        if (reg % 12 == CLK_DIV)
            return c->clk.div[g];
        return BIT(g == CLK_REF ? c->clk.ref_from : g == CLK_SYS ? c->clk.sys_from : 0);
    }
    const uint32_t words[] = {0xff,
                              0,
                              c->clk.reference,
                              c->clk.least,
                              c->clk.most,
                              c->clk.delay,
                              c->clk.interval,
                              c->clk.source,
                              c->clk.status,
                              c->clk.result,
                              c->clk.wake[0],
                              c->clk.wake[1],
                              c->clk.sleep[0],
                              c->clk.sleep[1],
                              c->clk.wake[0],
                              c->clk.wake[1],
                              0,
                              0,
                              0,
                              0};
    if (reg >= CLK_RESUS_CTRL && reg <= CLK_INTS)
        return words[(reg - CLK_RESUS_CTRL) / 4];
    if (reg < CLK_RESUS_CTRL) { /* DFTCLK, for tests in the factory */
        refuse(p, "CLOCKS_DFTCLK_XOSC_CTRL and its neighbours");
        return 0;
    }
    return no_register(p, "CLOCKS", reg);
}

static void generator_write(nh_part *p, chip *c, int g, uint32_t reg, uint32_t value, how how) {
    uint32_t was = c->clk.ctrl[g];
    if (reg == CLK_DIV) {
        c->clk.div[g] = put(c->clk.div[g], value, how) & divider_bits(g);
    } else if (reg == CLK_CTRL) {
        uint32_t aux = g <= GPOUT3 ? 15u << 5 : g == CLK_REF ? 3u << 5 : 7u << 5;
        uint32_t bits = aux | (g == CLK_REF ? 3 : g == CLK_SYS ? 1 : CLK_ENABLE | CLK_KILL | 0x130000);
        value = put(was, value, how) & (bits | (g <= GPOUT3 ? BIT(12) : 0));
        bool in_use = glitchless(g) ? (g == CLK_REF ? c->clk.ref_from : c->clk.sys_from) == 1 && (value & 3) == 1
                                    : (was & value & CLK_ENABLE) != 0;
        if (((was ^ value) & aux) && in_use)
            nh_fault(p,
                     "AUXSRC in %s_CTRL changes while the clock is in use, which can spoil what runs from it (DS "
                     "8.1.3.2)",
                     generator_names[g]);
        if (auxiliary(g, value) == GPIN && (glitchless(g) ? (value & 3) == 1 : (value & CLK_ENABLE) != 0))
            refuse(p, "a clock that comes in at a pin (GPIN0, GPIN1), or the first phase of PLL_USB");
        c->clk.ctrl[g] = value;
    } else {
        return; /* SELECTED can only be read */
    }
    clocks_update(p, c);
}

static void clocks_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg / 12 < GENERATORS) {
        generator_write(p, c, (int)reg / 12, reg % 12, value, how);
        return;
    }
    switch (reg) {
    case CLK_RESUS_CTRL:
        if (put(0xff, value, how) & ~0xffu)
            refuse(p, "the restart of clk_sys (CLK_SYS_RESUS_CTRL)");
        break;
    case FC0_REF_KHZ:
        c->clk.reference = put(c->clk.reference, value, how) & 0xfffff;
        break;
    case FC0_MIN_KHZ:
        c->clk.least = put(c->clk.least, value, how) & 0x1ffffff;
        break;
    case FC0_MAX_KHZ:
        c->clk.most = put(c->clk.most, value, how) & 0x1ffffff;
        break;
    case FC0_DELAY:
        c->clk.delay = put(c->clk.delay, value, how) & 7;
        break;
    case FC0_INTERVAL:
        c->clk.interval = put(c->clk.interval, value, how) & 15;
        break;
    case FC0_SRC:
        c->clk.source = put(c->clk.source, value, how) & 0xff;
        counter_start(p, c);
        break;
    case WAKE_EN0:
    case WAKE_EN1:
        value = put(c->clk.wake[reg == WAKE_EN1], value, how);
        if (value != ~0u && (reg == WAKE_EN0 || (value & CLOCKS_KNOWN) != CLOCKS_KNOWN))
            refuse(p, "taking single blocks off their clock (CLOCKS_WAKE_EN0, CLOCKS_WAKE_EN1)");
        break;
    case SLEEP_EN0:
        c->clk.sleep[0] = put(c->clk.sleep[0], value, how);
        break;
    case SLEEP_EN1:
        c->clk.sleep[1] = put(c->clk.sleep[1], value, how) & CLOCKS_KNOWN;
        break;
    case CLK_INTE:
    case CLK_INTF:
        if (value)
            refuse(p, "the interrupt of CLOCKS");
        break;
    default:
        if (reg < CLK_RESUS_CTRL || reg > CLK_INTS)
            clocks_read(p, c, n, reg);
    }
}

static const block_kind clocks_kind = {.read = clocks_read, .write = clocks_write, .reset = clocks_reset};

/* ----------------------------------------------------------------- ticks */

/* DS 8.5: every so many cycles of clk_ref, 0 for 512 of them, is an assumption */
static uint64_t ticker_period(const chip *c, int ticker) {
    uint32_t cycles = c->ticks.cycles[ticker];
    return c->ticks.on >> ticker & 1 ? c->clk.period[CLK_REF] * (cycles ? cycles : 512) : 0;
}

static void ticks_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    memset(&c->ticks, 0, sizeof c->ticks);
}

static uint32_t ticks_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    uint32_t which = reg / 12;
    stays(p, c, NEVER);
    if (which >= TICKERS)
        return no_register(p, "TICKS", reg);
    if (reg % 12 == 0)
        return c->ticks.on >> which & 1 ? 3 : 0;
    if (reg % 12 == 4)
        return c->ticks.cycles[which];
    nh_core_steady(p, 0);
    refuse(p, "the counters of the tick generators (TICKS_.._COUNT)");
    return 0;
}

static void ticks_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    uint32_t which = reg / 12;
    if (which >= TICKERS) {
        no_register(p, "TICKS", reg);
        return;
    }
    if (reg % 12 == 4)
        c->ticks.cycles[which] = put(c->ticks.cycles[which], value, how) & 0x1ff;
    else if (reg % 12 == 0)
        c->ticks.on = (c->ticks.on & ~BIT(which)) | (put(c->ticks.on >> which & 1, value, how) & 1) << which;
    clocks_update(p, c);
}

static const block_kind ticks_kind = {.read = ticks_read, .write = ticks_write, .reset = ticks_reset};
