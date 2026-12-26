/* generators.c - the clock generators and their frequency counter (DS 8.1). What each of them can be made from
 * is a table of the chip in its clock.c.
 *
 * Switches and dividers act at once; the few cycles that they take are left out. */

enum {
    CLK_CTRL = 0,
    CLK_DIV = 4,
    CLK_SELECTED = 8,
    CLK_RESUS_STATUS = CLK_RESUS_CTRL + 0x04,
    FC0_REF_KHZ = CLK_RESUS_CTRL + 0x08,
    FC0_MIN_KHZ = CLK_RESUS_CTRL + 0x0c,
    FC0_MAX_KHZ = CLK_RESUS_CTRL + 0x10,
    FC0_DELAY = CLK_RESUS_CTRL + 0x14,
    FC0_INTERVAL = CLK_RESUS_CTRL + 0x18,
    FC0_SRC = CLK_RESUS_CTRL + 0x1c,
    FC0_STATUS = CLK_RESUS_CTRL + 0x20,
    FC0_RESULT = CLK_RESUS_CTRL + 0x24,
    WAKE_EN0 = CLK_RESUS_CTRL + 0x28,
    WAKE_EN1 = CLK_RESUS_CTRL + 0x2c,
    SLEEP_EN0 = CLK_RESUS_CTRL + 0x30,
    SLEEP_EN1 = CLK_RESUS_CTRL + 0x34,
    ENABLED0 = CLK_RESUS_CTRL + 0x38,
    ENABLED1 = CLK_RESUS_CTRL + 0x3c,
    CLK_INTR = CLK_RESUS_CTRL + 0x40,
    CLK_INTE = CLK_RESUS_CTRL + 0x44,
    CLK_INTF = CLK_RESUS_CTRL + 0x48,
    CLK_INTS = CLK_RESUS_CTRL + 0x4c,
};
#define CLK_ENABLE BIT(11)
#define CLK_KILL BIT(10)

static bool glitchless(int generator) {
    return generator == CLK_REF || generator == CLK_SYS;
}

static uint64_t divided(uint64_t period, uint32_t div, uint32_t bits) {
    uint64_t whole = div >> CLK_FRACTION ? div >> CLK_FRACTION : (bits >> CLK_FRACTION) + 1;
    return period * whole + (period * (div & (BIT(CLK_FRACTION) - 1)) >> CLK_FRACTION);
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

/* Brings all clocks in line with the registers and the oscillators. */
static void clocks_update(nh_part *p, chip *c) {
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR), ring = 1 + nh_stimulus(p, STIM_ROSC_ERROR);
    uint64_t *period = c->clk.period;
    period[ROSC] = rosc_on(c) ? period_of(ROSC_HERTZ * ring * rosc_range(c->rosc.ctrl) / rosc_divider(c)) : 0;
    period[XOSC] = c->xosc.stable ? period_of(crystal(p) * error) : 0;
    period[LPOSC] = period_of(LPOSC_HERTZ);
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
    uint32_t source = c->clk.source;
    return c->clk.period[source < sizeof counted_from ? counted_from[source] : NO_CLOCK];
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
    double edges = floor(hertz_of(counted_clock(c)) * counter_interval(c) + 0.01);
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
        c->clk.div[g] = BIT(CLK_FRACTION);
    c->clk.ctrl[CLK_SYS] = CLK_SYS_RESET;
    c->clk.sys_from = CLK_SYS_RESET & 1;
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
    if (reg < CLK_RESUS_CTRL) { /* for tests in the factory */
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
