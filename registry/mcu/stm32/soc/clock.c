/* clock.c - oscillators, PLL, the system clock and its dividers (RCC, RM chapter 7), the range of the
 * core's regulator (PWR, RM chapter 6), and the wait states of the flash (RM 5.3.3). What the families
 * have at different places stands in clock_g4.c and clock_g0.c. */

enum {
    RCC_CR = 0x00,
    RCC_ICSCR = 0x04,
    RCC_CFGR = 0x08,
    RCC_PLLCFGR = 0x0c,
    RCC_CIER = 0x18,
    RCC_CIFR = 0x1c,
    RCC_CICR = 0x20,
};
/* RCC_CR */
#define HSION BIT(8)
#define HSIRDY BIT(10)
#define HSEON BIT(16)
#define HSERDY BIT(17)
#define HSEBYP BIT(18)
#define CSSON BIT(19)
#define PLLON BIT(24)
#define PLLRDY BIT(25)
#define CSSF BIT(8) /* of RCC_CIFR */
/* RCC_BDCR */
#define LSEBYP BIT(2)
#define RTCEN BIT(15)
#define BDRST BIT(16)
#define RMVF BIT(23) /* of RCC_CSR */

enum { O_HSI, O_HSE, O_PLL, O_HSI48, O_LSI, O_LSE, OSCILLATORS };

/* Where an oscillator is switched on and shows that it is ready, its flag in RCC_CIFR, and how long
 * it takes: DS table 42; table 40 with a crystal of 8 MHz; table 45; table 43; table 44; table 41.
 * DS12992 tables 38 to 43 have the same numbers for the STM32G031. */
typedef struct oscillator {
    size_t word;
    uint32_t on, ready, flag;
    nh_time starts;
} oscillator;
#define RCC_WORD(name) offsetof(chip, rcc.name)
static const oscillator oscillators[OSCILLATORS] = {
    [O_HSI] = {RCC_WORD(cr), HSION, HSIRDY, BIT(3), 800 * NH_NS},
    [O_HSE] = {RCC_WORD(cr), HSEON, HSERDY, BIT(4), 2 * NH_MS},
    [O_PLL] = {RCC_WORD(cr), PLLON, PLLRDY, BIT(5), 15 * NH_US},
#ifndef CHIP_IS_G0
    [O_HSI48] = {RCC_WORD(crrcr), BIT(0), BIT(1), BIT(10), 2500 * NH_NS},
#endif
    [O_LSI] = {RCC_WORD(csr), BIT(0), BIT(1), BIT(0), 80 * NH_US},
    [O_LSE] = {RCC_WORD(bdcr), BIT(0), BIT(1), BIT(1), 2 * NH_S},
};

/* timer.c */
static void slow_plan(chip *c);
/* pins.c */
static void mco_follows(nh_part *p, chip *c);
#ifndef CHIP_IS_G0
static void timers_lose_clock(nh_part *p, chip *c);
#endif

static uint32_t *oscillator_word(chip *c, int which) {
    return (uint32_t *)((char *)c + oscillators[which].word);
}

static bool oscillator_wanted(const chip *c, int which) {
    return *(const uint32_t *)((const char *)c + oscillators[which].word) & oscillators[which].on;
}

static bool oscillator_ready(const chip *c, int which) {
    return *(const uint32_t *)((const char *)c + oscillators[which].word) & oscillators[which].ready;
}

#ifdef PARAM_HSE_LASTS
static bool broken(nh_part *p) {
    double lasts = nh_param(p, PARAM_HSE_LASTS);
    return lasts > 0 && (double)nh_now(p) / NH_S >= lasts;
}
#endif

/* Hertz of a crystal that the board has and that is whole, 0 for none */
static double crystal(nh_part *p, int which) {
    (void)p;
#ifdef PARAM_HSE
    if (which == O_HSE)
        return broken(p) ? 0 : nh_param(p, PARAM_HSE);
#endif
#ifdef PARAM_LSE
    if (which == O_LSE)
        return nh_param(p, PARAM_LSE);
#endif
    (void)which;
    return 0;
}

static uint64_t period_of(double hertz) {
    return hertz > 0 ? (uint64_t)(1e15 / hertz + 0.5) : 0;
}

static double hertz_of(uint64_t period) {
    return period ? 1e15 / (double)period : 0;
}

static double hclk(const chip *c) {
    return hertz_of(c->rcc.hclk);
}

/* What HCLK and the clock of a bus are divided by */
static uint32_t ahb_divider(const chip *c);
static uint32_t apb_divider(const chip *c, int bus);

static uint32_t bus_cycles(const chip *c, int block) {
    int bus = blocks[block].bus;
    return bus >= APB1 && bus <= APB2 ? apb_divider(c, bus) : 1;
}

#ifdef CHIP_IS_G0
#include "clock_g0.c"
#else
#include "clock_g4.c"
#endif

static uint64_t pll_output(const chip *c, char which) {
    uint32_t divider = pll_divider(c->rcc.pllcfgr, which);
    return divider && oscillator_ready(c, O_PLL) ? c->rcc.period[O_PLL] * divider : 0;
}

/* RM 7.4.3: HPRE and PPREx */
static uint32_t ahb_divider(const chip *c) {
    static const uint16_t dividers[] = {2, 4, 8, 16, 64, 128, 256, 512};
    uint32_t code = c->rcc.cfgr >> HPRE_AT & 15;
    return code < 8 ? 1 : dividers[code - 8];
}

static uint32_t apb_divider(const chip *c, int bus) {
    uint32_t code = c->rcc.cfgr >> (bus == APB2 ? PPRE2_AT : PPRE1_AT) & 7;
    return code < 4 ? 1 : 2u << (code - 4);
}

/* RM 7.2.13: the timers get twice the clock of a bus that is divided. */
static uint32_t timer_cycles(const chip *c, int block) {
    uint32_t divider = bus_cycles(c, block);
    return divider > 1 ? divider / 2 : 1;
}

/* RM 7.4.3, RM0444 5.4.3: what MCOSEL puts out at the pin MCO, divided as MCOPRE says; 0 for nothing. Of the PLL that
 * is its output R. */
static uint64_t mco_period(const chip *c) {
    static const int8_t sources[] = {-1, -1, -1, O_HSI, O_HSE, -1, O_LSI, O_LSE, O_HSI48};
    uint32_t code = c->rcc.cfgr >> 24 & 15, divided = c->rcc.cfgr >> 28 & 7;
    uint64_t period = code == 1   ? c->rcc.sysclk
                      : code == 5 ? pll_output(c, 'R')
                      : code < sizeof sources && sources[code] >= 0 && oscillator_ready(c, sources[code])
                          ? c->rcc.period[sources[code]]
                          : 0;
    return period << divided;
}

static nh_out rcc_out(chip *c, int n, int signal) {
    (void)n;
    (void)signal;
    return c->rcc.mco ? PULSES : NH_LOW;
}

/* The oscillator that SW or SWS stand for, or -1 */
static int system_source(uint32_t code) {
    return code < sizeof system_sources ? system_sources[code] : -1;
}

/* ------------------------------------------------------------- the clocks */

/* Brings the clocks in line with the registers and with the oscillators, which are off by some part. */
static void clocks_update(nh_part *p, chip *c) {
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR);
    c->rcc.period[O_HSI] = period_of(16e6 * error);
#ifndef CHIP_IS_G0
    c->rcc.period[O_HSI48] = period_of(48e6 * error * (1 + crs_trim(c)));
#endif
    c->rcc.period[O_HSE] = period_of(crystal(p, O_HSE));
    c->rcc.period[O_LSI] = period_of(nh_stimulus(p, STIM_SLOW_CLOCK));
    c->rcc.period[O_LSE] = period_of(crystal(p, O_LSE));
    uint32_t r = c->rcc.pllcfgr, m = (r >> 4 & PLLM) + 1, multiplier = r >> 8 & 127;
    uint64_t input = c->rcc.period[(r & 3) == 3 ? O_HSE : O_HSI];
    c->rcc.period[O_PLL] = r & 2 && multiplier ? (input * m + multiplier / 2) / multiplier : 0;

    int source = system_source(c->rcc.cfgr >> SWS_AT & SW);
    c->rcc.sysclk = source == O_PLL   ? pll_output(c, 'R')
                    : source == O_HSI ? c->rcc.period[O_HSI] * hsi_divider(c)
                                      : c->rcc.period[source];
    if (c->stopped)
        c->rcc.sysclk = 0;
    else if (!c->rcc.sysclk)
        c->rcc.sysclk = c->rcc.period[O_HSI];
    uint64_t period = c->rcc.sysclk * ahb_divider(c);
    /* The oscillator's own deviation is allowed for in the limits. */
    double nominal = source == O_HSE || (source == O_PLL && (r & 3) == 3) ? 1 : error;
    double fast = hertz_of(c->rcc.sysclk) / nominal, core = hertz_of(period) / nominal;
    uint32_t wait = c->flash.acr & 15, needed = waits_needed(c, core - 1e3);
    if (fast > clock_limit(c) + 1e3)
        nh_fault(p, "SYSCLK is %.0f MHz, but %s of the regulator allows %.0f MHz (" CITE("6.1.5", "4.1.4") ")",
                 fast / 1e6, range_name(c), clock_limit(c) / 1e6);
    if (wait < needed)
        nh_fault(p,
                 "HCLK is %.0f MHz, but the flash is set to %u wait states and needs %u in %s (" CITE("table 29",
                                                                                                      "table 13") ")",
                 core / 1e6, (unsigned)wait, (unsigned)needed, range_name(c));
    c->rcc.hclk = period;
    c->rcc.pclk[0] = period * apb_divider(c, APB1);
    c->rcc.pclk[1] = period * apb_divider(c, APB2);
#ifndef CHIP_IS_G0
    /* RM 3.3.4 and 5.3.4: a miss copies "the line read" into its cache, and that is 64 bits. It costs as many cycles
     * as there are wait states. The chip gives up four such lines at once, those of 32 bytes in a row; here each goes
     * by itself. */
    bool cached = c->flash.acr & BIT(9), data_cached = c->flash.acr & BIT(10); /* ICEN, DCEN */
    uint32_t fill = cached ? wait : 0, data = wait << 1 | data_cached;
    if (wait > NH_WAIT_MAX && !(cached && data_cached)) {
        refuse(p, "code without the caches of the flash (ICEN and DCEN in FLASH_ACR) at so many wait states");
        wait = NH_WAIT_MAX;
    }
    if (fill != c->fills_with || !c->clocked_with) {
        c->fills_with = fill;
        nh_core_cache(p, &c->cache, sizeof c->cache, fill);
    }
    if (data != c->data_with || !c->clocked_with) {
        c->data_with = data;
        nh_core_data_cache(p, &c->data_cache, sizeof c->data_cache, data_cached ? wait : 0, data_cached ? 0 : wait);
    }
    wait = cached ? 0 : wait;
#else
    /* An STM32G0 reads four instructions at a time and the next ones ahead, so that only jumps wait
     * (RM0444 3.3.5). Its 16 bytes of cache, which would save some of that, are not counted, and neither
     * is what code without jumps waits while the prefetch is off (PRFTEN). */
#endif
    if (period != c->clocked_with || wait != c->waits_with) {
        c->clocked_with = period;
        c->waits_with = wait;
        nh_cortex_clock(p, c, period, wait);
        c->replan = true;
    }
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->clock)
            blocks[n].kind->clock(p, c, blocks[n].n);
    mco_follows(p, c);
    supply_current(p, c);
}

/* Clocks or resets of blocks have changed. */
static void blocks_open(nh_part *p, chip *c) {
    memset(c->open, 0, sizeof c->open);
    for (int n = 0; n < REGISTER_BLOCKS; n++) {
        const block *b = &blocks[n];
        if (b->bus == FREE || (!c->stopped && c->rcc.on[b->bus] & ~c->rcc.reset[b->bus] & BIT(b->bit)))
            c->open[n / 32] |= BIT(n % 32);
    }
    nh_core_hides(p);
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->clock)
            blocks[n].kind->clock(p, c, blocks[n].n);
}

static void rcc_irq(nh_part *p, chip *c) {
    irq_line(p, c, IRQ_RCC, c->rcc.cifr & c->rcc.cier);
}

/* Not published. A program that does not wait for SWS notices. */
enum { SWITCH_CYCLES = 8 };

/* RM 7.2.7: the switch happens once the new clock is ready. */
static void switch_due(nh_part *p, chip *c, int n) {
    (void)n;
    uint32_t code = c->rcc.cfgr & SW;
    int to = system_source(code);
    if (to < 0 || !oscillator_ready(c, to))
        return;
    if (to == O_PLL && !pll_output(c, 'R')) {
        nh_fault(p, "SYSCLK is switched to the PLL, whose output R is off (PLLREN, " CITE("7.4.4", "5.4.4") ")");
        return;
    }
    c->rcc.cfgr = (c->rcc.cfgr & ~(SW << SWS_AT)) | code << SWS_AT;
    clocks_update(p, c);
}

/* DS table 45, for the STM32G031 DS12992 table 43 */
static void pll_check(nh_part *p, const chip *c) {
    uint32_t r = c->rcc.pllcfgr, multiplier = r >> 8 & 127;
    /* ST's own examples give the PLL all 16 MHz of an oscillator that may be 2 % fast: the limits are meant
     * for what it is said to have. */
    double nominal = (r & 3) == 3 ? 1 : 1 + nh_stimulus(p, STIM_CLOCK_ERROR);
    double input = hertz_of(c->rcc.period[(r & 3) == 3 ? O_HSE : O_HSI]) / nominal / ((r >> 4 & PLLM) + 1),
           vco = input * multiplier;
    double top = c->pwr.range2 ? 128e6 : 344e6;
    if (!(r & 2))
        nh_fault(p, "the PLL is switched on without a clock at its input (PLLSRC in RCC_PLLCFGR)");
    else if (multiplier < 8 || multiplier > PLLN_MAX)
        nh_fault(p, "PLLN is %u, but has to be 8 to %u (" CITE("7.4.4", "5.4.4") ")", (unsigned)multiplier,
                 (unsigned)PLLN_MAX);
    else if (input < 2.66e6 * 0.999 || input > 16e6 * 1.001)
        nh_fault(p, "the PLL gets %.2f MHz behind PLLM, but needs 2.66 to 16 MHz (" DS_("table 45", "table 43") ")",
                 input / 1e6);
    else if (vco < 96e6 * 0.999 || vco > top * 1.001)
        nh_fault(p, "the PLL runs at %.0f MHz, but has to be from 96 to %.0f MHz (" DS_("table 45", "table 43") ")",
                 vco / 1e6, top / 1e6);
}

static void oscillator_due(nh_part *p, chip *c, int which) {
    const oscillator *o = &oscillators[which];
    *oscillator_word(c, which) |= o->ready;
    c->rcc.cifr |= o->flag;
    rcc_irq(p, c);
#ifdef PARAM_HSE_LASTS
    if (which == O_HSE && nh_param(p, PARAM_HSE_LASTS) > 0)
        wait_time(c, WAIT_CRYSTAL, (nh_time)(nh_param(p, PARAM_HSE_LASTS) * NH_S));
#endif
    if (which == O_HSI || which == O_HSE) {
        uint32_t source = c->rcc.pllcfgr & 3;
        if (oscillator_wanted(c, O_PLL) && source == (which == O_HSI ? 2 : 3))
            wait_time(c, WAIT_PLL, c->now + oscillators[O_PLL].starts);
    }
    clocks_update(p, c);
    slow_plan(c);
    wait_cycle(c, WAIT_SWITCH, c->cycle + SWITCH_CYCLES);
}

static bool in_use(const chip *c, int which);

#ifndef CHIP_IS_G0
/* The crystal has broken. RM 7.2.9: with the clock security system on, HSE goes off, and the PLL with it if it lives
 * on HSE; HSI16 takes over; the timers get a break and the core an NMI. How long the detector takes is not
 * published: here nothing. NMI comes once, where a chip repeats it until CSSC. */
static void crystal_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (!oscillator_ready(c, O_HSE) || (c->rcc.cr & HSEBYP))
        return;
    bool drives = in_use(c, O_HSE), feeds = (c->rcc.pllcfgr & 3) == 3;
    if (!(c->rcc.cr & CSSON)) {
        nh_fault(p, "the crystal of HSE has stopped and nothing watches it (CSSON in RCC_CR, RM 7.2.9)%s",
                 drives ? ": what a chip does now is not known, here it goes on with HSI16" : "");
    } else {
        c->rcc.cr &= ~(HSEON | HSERDY);
        if (feeds)
            c->rcc.cr &= ~(PLLON | PLLRDY);
        if (feeds)
            wait_time(c, WAIT_PLL, NEVER);
        if (drives) {
            c->rcc.cr |= HSION | HSIRDY;
            c->rcc.cfgr = (c->rcc.cfgr & ~(SW | SW << SWS_AT)) | 1u << SWS_AT | 1u;
        }
        c->rcc.cifr |= CSSF;
        nh_note(p, "the crystal of HSE has stopped; the clock security system has told the timers and the core");
        timers_lose_clock(p, c);
        core_nmi(p, c);
    }
    slow_plan(c);
    clocks_update(p, c);
}
#endif

/* An oscillator is switched on or off. */
static void oscillator_switch(nh_part *p, chip *c, int which, bool on) {
    const oscillator *o = &oscillators[which];
    uint32_t *word = oscillator_word(c, which);
    int wait = WAIT_HSI + which;
    if (on == oscillator_wanted(c, which))
        return;
    *word = on ? *word | o->on : *word & ~(o->on | o->ready);
    if (!on) {
        wait_time(c, wait, NEVER);
        slow_plan(c);
        return;
    }
    nh_time starts = o->starts;
    if (which == O_PLL) {
        clocks_update(p, c);
        pll_check(p, c);
        if (!oscillator_ready(c, (c->rcc.pllcfgr & 3) == 3 ? O_HSE : O_HSI))
            return; /* it begins when its input has come */
    }
    if (which == O_HSE || which == O_LSE) {
        if (!crystal(p, which)) {
            nh_note(p, "%s is switched on, but the board has no crystal for it, or it has broken",
                    which == O_HSE ? "HSE" : "LSE");
            return;
        }
    }
    wait_time(c, wait, c->now + starts);
}

/* ------------------------------------------------------- registers of RCC */

static void rcc_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    uint32_t bdcr = c->rcc.bdcr;
    memset(&c->rcc, 0, sizeof c->rcc);
    c->rcc.cr = HSION | HSIRDY;
    c->rcc.icscr = ICSCR_SHIPPED;
    c->rcc.cfgr = CFGR_RESET;
    c->rcc.pllcfgr = 0x00001000;
    c->rcc.on[AHB1] = 0x00000100; /* the interface of the flash */
#ifndef CHIP_IS_G0
    c->rcc.on[APB1] = BIT(10); /* and that of RTC, RM 7.4.17 */
#endif
    c->rcc.bdcr = bdcr;
    for (int bus = 0; bus < BUSES; bus++)
        c->rcc.in_sleep[bus] = ~0u;
}

/* The bits of the resets and enables that belong to a block */
static uint32_t bus_bits(int bus) {
    uint32_t bits = bus == APB1 ? BIT(10) : 0; /* the interface of the clock */
    for (int n = 0; n < REGISTER_BLOCKS; n++)
        bits |= blocks[n].bus == bus ? BIT(blocks[n].bit) : 0;
    return bits;
}

static uint32_t rcc_word(nh_part *p, chip *c, uint32_t reg) {
    switch (reg) {
    case RCC_CR:
        return c->rcc.cr;
    case RCC_ICSCR:
        return c->rcc.icscr;
    case RCC_CFGR:
        return c->rcc.cfgr;
    case RCC_PLLCFGR:
        return c->rcc.pllcfgr;
    case RCC_CIER:
        return c->rcc.cier;
    case RCC_CIFR:
        return c->rcc.cifr;
    case RCC_CICR:
        return 0;
#ifndef CHIP_IS_G0
    case RCC_CRRCR:
        return c->rcc.crrcr;
    case RCC_CCIPR2:
        return c->rcc.ccipr2;
#endif
    case RCC_CCIPR:
        return c->rcc.ccipr;
    case RCC_BDCR:
        return c->rcc.bdcr;
    case RCC_CSR:
        return c->rcc.csr | c->reset_flags;
    }
    int bus = bus_register(reg, RCC_RSTR);
    if (bus >= 0)
        return c->rcc.reset[bus];
    bus = bus_register(reg, RCC_ENR);
    if (bus >= 0)
        return c->rcc.on[bus];
    bus = bus_register(reg, RCC_SMENR);
    if (bus >= 0)
        return c->rcc.in_sleep[bus] & bus_bits(bus);
    no_register(p, "RCC", reg);
    return 0;
}

static uint32_t rcc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    stays(p, c, NEVER);
    return rcc_word(p, c, reg & ~3u) >> 8 * (reg & 3) & lanes(bytes);
}

/* RM 7.2.7: an oscillator that SYSCLK comes from, directly or through the PLL, stays on. */
static bool in_use(const chip *c, int which) {
    int now = system_source(c->rcc.cfgr >> SWS_AT & SW), source = c->rcc.pllcfgr & 3;
    return which == now || (now == O_PLL && which == (source == 2 ? O_HSI : source == 3 ? O_HSE : O_PLL));
}

static void write_cr(nh_part *p, chip *c, uint32_t value) {
#ifdef CHIP_IS_G0
    if (value & CSSON)
        refuse(p, "the clock security system (CSSON in RCC_CR)");
    c->rcc.cr = (c->rcc.cr & ~CR_PLAIN) | (value & CR_PLAIN);
#else
    c->rcc.cr = (c->rcc.cr & ~CR_PLAIN) | (value & (CR_PLAIN | CSSON)); /* only a reset clears CSSON */
#endif
    static const uint8_t which[] = {O_HSI, O_HSE, O_PLL};
    for (int i = 0; i < 3; i++) {
        bool on = value & oscillators[which[i]].on;
        if (!on && oscillator_wanted(c, which[i]) && in_use(c, which[i]))
            nh_fault(p, "the clock that SYSCLK comes from cannot be switched off (" CITE("7.2.7", "5.2.7") ")");
        else
            oscillator_switch(p, c, which[i], on);
    }
    clocks_update(p, c);
    pads_refresh(p, c); /* a crystal takes its pins */
}

static void write_cfgr(nh_part *p, chip *c, uint32_t value) {
    if (mco_reserved(value))
        nh_fault(p, "MCOSEL or MCOPRE in RCC_CFGR is set to a reserved value (%s)", CITE("7.4.3", "5.4.3"));
    if (system_source(value & SW) < 0)
        /* ChibiOS does this each time a G4 starts, while HSI is SYSCLK, and its boards run. */
        nh_note(p, "SW in RCC_CFGR is set to the reserved value %u; it is assumed that SYSCLK stays as it is (%s)",
                (unsigned)(value & SW), CITE("7.4.3", "5.4.3"));
    bool switches = (value ^ c->rcc.cfgr) & SW;
    c->rcc.cfgr = (value & CFGR_PLAIN) | (c->rcc.cfgr & SW << SWS_AT);
    if (switches)
        wait_cycle(c, WAIT_SWITCH, c->cycle + SWITCH_CYCLES);
    clocks_update(p, c);
}

static void write_pllcfgr(nh_part *p, chip *c, uint32_t value) {
    uint32_t outputs = PLLPEN | PLLQEN | PLLREN;
    if (((value ^ c->rcc.pllcfgr) & ~outputs) && (c->rcc.cr & PLLON)) {
        nh_fault(p, "RCC_PLLCFGR takes new factors only while the PLL is off (" CITE("7.4.4", "5.4.4") ")");
        value = (value & outputs) | (c->rcc.pllcfgr & ~outputs);
    }
    if (!(value & PLLREN) && system_source(c->rcc.cfgr >> SWS_AT & SW) == O_PLL) {
        nh_fault(p, "the output of the PLL that SYSCLK comes from cannot be switched off (" CITE("7.4.4", "5.4.4") ")");
        value |= PLLREN;
    }
    if (pll_reserved(value))
        nh_fault(p, "a divider in RCC_PLLCFGR is set to a reserved value (" CITE("7.4.4", "5.4.4") ")");
    c->rcc.pllcfgr = value & PLLCFGR_PLAIN;
    clocks_update(p, c);
}

/* Blocks whose bits go up are put back to their initial state. */
static void write_resets(nh_part *p, chip *c, int bus, uint32_t value) {
    uint32_t held = value & ~c->rcc.reset[bus];
    c->rcc.reset[bus] = value;
    blocks_open(p, c);
    for (int n = 0; n < REGISTER_BLOCKS; n++) {
        const block *b = &blocks[n];
        if (b->bus == bus && (held & BIT(b->bit)) && b->kind->reset)
            b->kind->reset(p, c, b->n);
    }
}

static void write_enables(nh_part *p, chip *c, int bus, uint32_t value) {
    if (value & ~bus_bits(bus))
        nh_fault(p, "a clock is switched on for a block that this chip does not have (RCC offset 0x%02x, bits 0x%08x)",
                 (unsigned)(RCC_ENR + 4 * bus), (unsigned)(value & ~bus_bits(bus)));
    c->rcc.on[bus] = value & bus_bits(bus);
    blocks_open(p, c);
}

static void rcc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    value = merged(rcc_word(p, c, word), value, reg & 3, bytes);
    int bus = bus_register(word, RCC_RSTR), on = bus_register(word, RCC_ENR);
    int asleep = bus_register(word, RCC_SMENR);
    if (bus >= 0) {
        write_resets(p, c, bus, value & bus_bits(bus));
        return;
    }
    if (on >= 0) {
        write_enables(p, c, on, value);
        return;
    }
    if (asleep >= 0) {
        c->rcc.in_sleep[asleep] = value | ~bus_bits(asleep);
        return;
    }
    switch (word) {
    case RCC_CR:
        write_cr(p, c, value);
        break;
    case RCC_ICSCR:
        if ((value ^ c->rcc.icscr) & HSITRIM)
            refuse(p, "trimming the internal oscillator (HSITRIM in RCC_ICSCR)");
        break;
    case RCC_CFGR:
        write_cfgr(p, c, value);
        break;
    case RCC_PLLCFGR:
        write_pllcfgr(p, c, value);
        break;
    case RCC_CIER:
        c->rcc.cier = value & CIER_PLAIN;
        rcc_irq(p, c);
        break;
    case RCC_CIFR:
        break;
    case RCC_CICR:
        c->rcc.cifr &= ~value;
        rcc_irq(p, c);
        break;
    case RCC_CCIPR:
#ifdef CHIP_IS_G0
        if (value & BIT(22))
            refuse(p, "TIM1 with the clock of the PLL (TIM1SEL in RCC_CCIPR)");
#endif
        c->rcc.ccipr = value;
        clocks_update(p, c);
        break;
#ifndef CHIP_IS_G0
    case RCC_CCIPR2:
        if (value & ~(CANS > 1 ? 3u : 0u))
            refuse(p, "what is set in RCC_CCIPR2, but for I2C4SEL,");
        c->rcc.ccipr2 = value & (CANS > 1 ? 3 : 0);
        clocks_update(p, c);
        break;
    case RCC_CRRCR:
        oscillator_switch(p, c, O_HSI48, value & 1);
        clocks_update(p, c);
        break;
#endif
    case RCC_BDCR:
        if (!(c->pwr.cr1 & BIT(8)) && value != c->rcc.bdcr) {
            nh_fault(p, "RCC_BDCR is written while DBP in PWR_CR1 protects it (" CITE("7.4.27", "5.4.23") ")");
            break;
        }
        if (value & 0x03000020 || (value & 0x300) == 0x300)
            refuse(p, "what RCC_BDCR switches on beside LSE and RTC, and RTC with the clock of HSE");
        if (c->rcc.bdcr & 0x300 && (value ^ c->rcc.bdcr) & 0x300 && !(value & BDRST)) {
            nh_fault(p, "RTC gets another clock only after a reset of its domain, BDRST in RCC_BDCR (" CITE(
                            "7.4.27", "5.4.23") ")");
            value = (value & ~0x300u) | (c->rcc.bdcr & 0x300);
        }
        c->rcc.bdcr = (c->rcc.bdcr & 3) | (value & 0x831c);
        oscillator_switch(p, c, O_LSE, value & 1);
        if (value & BDRST) {
            oscillator_switch(p, c, O_LSE, false);
            c->rcc.bdcr = BDRST; /* it stays reset until the bit goes */
            rtc_clear(p, c);
        }
        clocks_update(p, c);
        break;
    case RCC_CSR:
        if (value & RMVF)
            c->reset_flags = 0;
        oscillator_switch(p, c, O_LSI, (value & 1) || c->comms.iwdg.on);
        clocks_update(p, c);
        break;
    default:
        no_register(p, "RCC", reg);
    }
}

static const block_kind rcc_kind = {.read = rcc_read, .write = rcc_write, .reset = rcc_reset, .out = rcc_out};
