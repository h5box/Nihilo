/* clock.c - oscillators, PLL, the system clock and its dividers (RCC, RM chapter 7), and the wait states
 * of the flash (RM 3.5.1). */

enum {
    RCC_CR = 0x00,
    RCC_PLLCFGR = 0x04,
    RCC_CFGR = 0x08,
    RCC_CIR = 0x0c,
    RCC_AHB1RSTR = 0x10,
    RCC_AHB1ENR = 0x30,
    RCC_AHB1LPENR = 0x50,
    RCC_BDCR = 0x70,
    RCC_CSR = 0x74,
    RCC_SSCGR = 0x80,
    RCC_PLLI2SCFGR = 0x84,
};
/* RCC_CR */
#define HSION BIT(0)
#define HSIRDY BIT(1)
#define HSITRIM (31u << 3)
#define HSEON BIT(16)
#define HSERDY BIT(17)
#define HSEBYP BIT(18)
#define CSSON BIT(19)
#define PLLON BIT(24)
#define PLLRDY BIT(25)
#define PLLI2SON BIT(26)
/* RCC_CFGR */
#define SW 3u
#define SWS 0xcu
enum { SW_HSI, SW_HSE, SW_PLL };
#define CSSF BIT(7)          /* of RCC_CIR */
#define PLL_FROM_HSE BIT(22) /* PLLSRC in RCC_PLLCFGR */
#define CCMDATARAMEN BIT(20) /* RCC_AHB1ENR */
/* RCC_BDCR and RCC_CSR */
#define LSEBYP BIT(2)
#define RTCEN BIT(15)
#define BDRST BIT(16)
#define RMVF BIT(24)

enum { O_HSI, O_HSE, O_PLL, O_LSI, O_LSE, OSCILLATORS };

/* Where an oscillator is switched on and shows that it is ready, its flag in RCC_CIR, and how long
 * it takes: DS tables 34, 32, 36, 35 and 33. For the PLL, 75 to 300 us, a time between. */
typedef struct oscillator {
    size_t word;
    uint32_t on, ready, flag;
    nh_time starts;
} oscillator;
#define RCC_WORD(name) offsetof(chip, rcc.name)
static const oscillator oscillators[OSCILLATORS] = {
    [O_HSI] = {RCC_WORD(cr), HSION, HSIRDY, BIT(2), 2200 * NH_NS},
    [O_HSE] = {RCC_WORD(cr), HSEON, HSERDY, BIT(3), 2 * NH_MS},
    [O_PLL] = {RCC_WORD(cr), PLLON, PLLRDY, BIT(4), 150 * NH_US},
    [O_LSI] = {RCC_WORD(csr), BIT(0), BIT(1), BIT(0), 15 * NH_US},
    [O_LSE] = {RCC_WORD(bdcr), BIT(0), BIT(1), BIT(1), 2 * NH_S},
};

static void timers_lose_clock(nh_part *p, chip *c); /* timer.c */

static uint32_t *oscillator_word(chip *c, int which) {
    return (uint32_t *)((char *)c + oscillators[which].word);
}

static bool oscillator_wanted(const chip *c, int which) {
    return *(const uint32_t *)((const char *)c + oscillators[which].word) & oscillators[which].on;
}

static bool oscillator_ready(const chip *c, int which) {
    return *(const uint32_t *)((const char *)c + oscillators[which].word) & oscillators[which].ready;
}

static uint64_t period_of(double hertz) {
    return hertz > 0 ? (uint64_t)(1e15 / hertz + 0.5) : 0;
}

static double hertz_of(uint64_t period) {
    return period ? 1e15 / (double)period : 0;
}

/* --------------------------------------------------------------- dividers */

static int pll_input(const chip *c) {
    return c->rcc.pllcfgr & PLL_FROM_HSE ? O_HSE : O_HSI;
}

/* RM 7.3.2: the output for SYSCLK is VCO / PLLP. */
static uint64_t pll_output(const chip *c) {
    return oscillator_ready(c, O_PLL) ? c->rcc.period[O_PLL] * 2 * ((c->rcc.pllcfgr >> 16 & 3) + 1) : 0;
}

/* RM 7.3.3: HPRE and PPREx */
static uint32_t ahb_divider(const chip *c) {
    static const uint16_t dividers[] = {2, 4, 8, 16, 64, 128, 256, 512};
    uint32_t code = c->rcc.cfgr >> 4 & 15;
    return code < 8 ? 1 : dividers[code - 8];
}

static uint32_t apb_divider(const chip *c, int bus) {
    uint32_t code = c->rcc.cfgr >> (bus == APB2 ? 13 : 10) & 7;
    return code < 4 ? 1 : 2u << (code - 4);
}

static uint32_t bus_cycles(const chip *c, int block) {
    int bus = blocks[block].bus;
    return bus == APB1 || bus == APB2 ? apb_divider(c, bus) : 1;
}

/* ------------------------------------------------------------- the clocks */

/* RM 7.2, figure 21: the timers get twice the clock of a bus that is divided. */
static uint32_t timer_cycles(const chip *c, int block) {
    uint32_t divider = bus_cycles(c, block);
    return divider > 1 ? divider / 2 : 1;
}

/* Megahertz that one more wait state allows, by the supply: RM table 11 */
static double hertz_per_wait(nh_part *p) {
    double volts = nh_volts(p, PIN_VDD);
    return volts >= 2.7 ? 30e6 : volts >= 2.4 ? 24e6 : volts >= 2.1 ? 22e6 : 20e6;
}

/* DS table 14. The oscillator's own deviation is allowed for: `error` */
static void clocks_check(nh_part *p, const chip *c, double error) {
    double core = hertz_of(c->rcc.hclk) / error, limit = c->pwr.scale2 ? 144e6 : 168e6, slack = 1e3;
    double one = core / apb_divider(c, APB1), two = core / apb_divider(c, APB2), each = hertz_per_wait(p);
    uint32_t wait = c->flash.acr & 7;
    if (core > limit + slack)
        nh_fault(p, "HCLK is %.0f MHz, but scale %d of the regulator allows %.0f MHz (DS table 14)", core / 1e6,
                 c->pwr.scale2 ? 2 : 1, limit / 1e6);
    if (one > 42e6 + slack || two > 84e6 + slack)
        nh_fault(p, "PCLK1 is %.0f MHz and PCLK2 %.0f MHz, but 42 and 84 MHz are the limits (DS table 14)", one / 1e6,
                 two / 1e6);
    if (core > each * (wait + 1) + slack)
        nh_fault(p,
                 "HCLK is %.0f MHz, but with %u wait states of the flash at this supply only %.0f MHz are "
                 "allowed (RM table 11)",
                 core / 1e6, (unsigned)wait, each * (wait + 1) / 1e6);
}

static bool broken(nh_part *p) {
    double lasts = nh_param(p, PARAM_HSE_LASTS);
    return lasts > 0 && (double)nh_now(p) / NH_S >= lasts;
}

/* Brings the clocks in line with the registers and with the oscillators, which are off by some part. */
static void clocks_update(nh_part *p, chip *c) {
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR);
    c->rcc.period[O_HSI] = period_of(16e6 * error);
    c->rcc.period[O_HSE] = broken(p) ? 0 : period_of(nh_param(p, PARAM_HSE));
    c->rcc.period[O_LSE] = period_of(nh_param(p, PARAM_LSE));
    c->rcc.period[O_LSI] = period_of(nh_stimulus(p, STIM_SLOW_CLOCK));
    uint32_t r = c->rcc.pllcfgr, m = r & 63, multiplier = r >> 6 & 511, source = (c->rcc.cfgr & SWS) >> 2;
    c->rcc.period[O_PLL] = multiplier ? (c->rcc.period[pll_input(c)] * m + multiplier / 2) / multiplier : 0;
    c->rcc.sysclk = source == SW_PLL ? pll_output(c) : c->rcc.period[source == SW_HSE ? O_HSE : O_HSI];
    if (c->stopped)
        c->rcc.sysclk = 0;
    else if (!c->rcc.sysclk)
        c->rcc.sysclk = c->rcc.period[O_HSI];
    uint64_t period = c->rcc.hclk = c->rcc.sysclk * ahb_divider(c);
    clocks_check(p, c, source == SW_HSE || (source == SW_PLL && pll_input(c) == O_HSE) ? 1 : error);
    /* The caches and the prefetch hide the wait states (DS 3.2), which are only paid while the one for
     * instructions is off (ICEN). What a miss costs is not counted. The flash gives four words at a
     * time (RM 3.3), so without the cache each word pays a quarter, rounded up: an estimate. */
    uint32_t wait = c->flash.acr & BIT(9) ? 0 : ((c->flash.acr & 7) + 3) / 4;
    if (period != c->clocked_with || wait != c->waits_with) {
        c->clocked_with = period;
        c->waits_with = wait;
        nh_cortex_clock(p, c, period, wait);
        c->replan = true;
    }
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->clock)
            blocks[n].kind->clock(p, c, blocks[n].n);
    supply_current(p, c);
}

/* The clocks in RCC_xENR of which one is enough for a block. What the converters have in common needs any of theirs:
 * the manual does not say so, but ST's examples set ADC_CCR with the clock of ADC3 alone. */
static uint32_t clock_bits(int n) {
    return n == B_ADC_COMMON ? BIT(8) | BIT(9) | BIT(10) : BIT(blocks[n].bit);
}

/* Clocks or resets of blocks have changed. */
static void blocks_open(nh_part *p, chip *c) {
    memset(c->open, 0, sizeof c->open);
    for (int n = 0; n < REGISTER_BLOCKS; n++) {
        const block *b = &blocks[n];
        if (b->bus == FREE || (!c->stopped && c->rcc.on[b->bus] & ~c->rcc.reset[b->bus] & clock_bits(n)))
            c->open[n / 32] |= BIT(n % 32);
    }
    nh_core_hides(p);
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->clock)
            blocks[n].kind->clock(p, c, blocks[n].n);
}

static void rcc_irq(nh_part *p, chip *c) {
    irq_line(p, c, IRQ_RCC, c->rcc.cir & c->rcc.cir >> 8 & 0x3f);
}

/* Not published. A program that does not wait for SWS notices. */
enum { SWITCH_CYCLES = 8 };

/* RM 7.2.6: the switch happens once the new clock is ready. */
static void switch_due(nh_part *p, chip *c, int n) {
    (void)n;
    uint32_t to = c->rcc.cfgr & SW;
    if (!oscillator_ready(c, to == SW_PLL ? O_PLL : to == SW_HSE ? O_HSE : O_HSI))
        return;
    c->rcc.cfgr = (c->rcc.cfgr & ~SWS) | to << 2;
    clocks_update(p, c);
}

/* RM 7.3.2 and DS table 36 */
static void pll_check(nh_part *p, const chip *c) {
    uint32_t r = c->rcc.pllcfgr, m = r & 63, multiplier = r >> 6 & 511, divider = 2 * ((r >> 16 & 3) + 1);
    double input = m ? hertz_of(c->rcc.period[pll_input(c)]) / m : 0, vco = input * multiplier;
    if (m < 2 || multiplier < 50 || multiplier > 432 || (r >> 24 & 15) < 2)
        nh_fault(p,
                 "RCC_PLLCFGR has PLLM = %u, PLLN = %u and PLLQ = %u, but 2 to 63, 50 to 432 and 2 to 15 are allowed "
                 "(RM 7.3.2)",
                 (unsigned)m, (unsigned)multiplier, (unsigned)(r >> 24 & 15));
    else if (input && (input < 0.95e6 * 0.96 || input > 2.1e6 * 1.05))
        nh_fault(p, "the PLL gets %.2f MHz behind PLLM, but needs 0.95 to 2.1 MHz (DS table 36)", input / 1e6);
    else if (input && (vco < 100e6 * 0.96 || vco > 432e6 * 1.05))
        nh_fault(p, "the PLL runs at %.0f MHz, but has to be from 100 to 432 MHz (DS table 36)", vco / 1e6);
    else if (input && vco / divider < 24e6 * 0.96)
        nh_fault(p, "the PLL gives %.0f MHz behind PLLP, but at least 24 MHz are allowed (DS table 36)",
                 vco / divider / 1e6);
}

static void oscillator_due(nh_part *p, chip *c, int which) {
    const oscillator *o = &oscillators[which];
    *oscillator_word(c, which) |= o->ready;
    c->rcc.cir |= o->flag;
    rcc_irq(p, c);
    if (which == O_HSE && nh_param(p, PARAM_HSE_LASTS) > 0)
        wait_time(c, WAIT_CRYSTAL, (nh_time)(nh_param(p, PARAM_HSE_LASTS) * NH_S));
    if (which != O_PLL && which == pll_input(c) && oscillator_wanted(c, O_PLL) && !oscillator_ready(c, O_PLL))
        wait_time(c, WAIT_PLL, c->now + oscillators[O_PLL].starts);
    clocks_update(p, c);
    wait_cycle(c, WAIT_SWITCH, c->cycle + SWITCH_CYCLES);
}

static bool in_use(const chip *c, int which);

/* The crystal has broken. RM 7.2.7: with the clock security system on, HSE goes off, and the PLL with it if SYSCLK
 * comes from there; HSI takes over; the timers get a break and the core an NMI. How long the detector takes is not
 * published: here nothing. NMI comes once, where a chip repeats it until CSSC. */
static void crystal_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (!oscillator_ready(c, O_HSE) || (c->rcc.cr & HSEBYP))
        return;
    bool drives = in_use(c, O_HSE);
    if (!(c->rcc.cr & CSSON)) {
        nh_fault(p, "the crystal of HSE has stopped and nothing watches it (CSSON in RCC_CR, RM 7.2.7)%s",
                 drives ? ": what a chip does now is not known, here it goes on with HSI" : "");
        clocks_update(p, c);
        return;
    }
    c->rcc.cr &= ~(HSEON | HSERDY);
    if (pll_input(c) == O_HSE) { /* a PLL without its clock does not run either way */
        c->rcc.cr &= ~(PLLON | PLLRDY);
        wait_time(c, WAIT_PLL, NEVER);
    }
    if (drives) {
        c->rcc.cr |= HSION | HSIRDY;
        c->rcc.cfgr &= ~(SW | SWS);
    }
    c->rcc.cir |= CSSF;
    nh_note(p, "the crystal of HSE has stopped; the clock security system has told the timers and the core");
    timers_lose_clock(p, c);
    core_nmi(p, c);
    clocks_update(p, c);
    pads_refresh(p, c);
}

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
        return;
    }
    if (which == O_PLL) {
        clocks_update(p, c);
        pll_check(p, c);
        if (!oscillator_ready(c, pll_input(c)))
            return; /* it begins when its input has come */
    }
    if ((which == O_LSE || which == O_HSE) && !c->rcc.period[which]) {
        nh_note(p, "%s is switched on, but the board has no crystal for it, or it has broken",
                which == O_HSE ? "HSE" : "LSE");
        return;
    }
    wait_time(c, wait, c->now + o->starts);
}

/* ------------------------------------------------------- registers of RCC */

static void rcc_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    uint32_t bdcr = c->rcc.bdcr;
    memset(&c->rcc, 0, sizeof c->rcc);
    c->rcc.cr = 16 << 3 | HSION | HSIRDY; /* HSICAL, which differs from chip to chip, reads as 0 */
    c->rcc.pllcfgr = 0x24003010;
    c->rcc.on[AHB1] = CCMDATARAMEN;
    c->rcc.bdcr = bdcr;
    for (int bus = 0; bus < BUSES; bus++)
        c->rcc.in_sleep[bus] = ~0u;
}

/* RM 7.3.9: ADCRST resets all converters, the bits after it, where the enables of two of them are, do
 * not exist. */
#define ADC_RESETS (BIT(9) | BIT(10))

/* What has a clock but no reset */
#define NO_RESETS (CCMDATARAMEN | BIT(18)) /* and BKPSRAM */

/* The bits of the resets and enables that belong to a block */
static uint32_t bus_bits(int bus) {
    uint32_t bits = bus == AHB1 ? CCMDATARAMEN : 0;
    for (int n = 0; n < REGISTER_BLOCKS; n++)
        bits |= blocks[n].bus == bus ? BIT(blocks[n].bit) : 0;
    return bits;
}

/* Number of a bus in three groups of registers with 8 words each, or -1 */
static int bus_register(uint32_t reg, uint32_t first) {
    uint32_t n = (reg - first) / 4;
    return reg >= first && n <= APB2 && n != 3 ? (int)n : -1;
}

static uint32_t rcc_word(nh_part *p, chip *c, uint32_t reg) {
    switch (reg) {
    case RCC_CR:
        return c->rcc.cr;
    case RCC_PLLCFGR:
        return c->rcc.pllcfgr;
    case RCC_CFGR:
        return c->rcc.cfgr;
    case RCC_CIR:
        return c->rcc.cir;
    case RCC_BDCR:
        return c->rcc.bdcr;
    case RCC_CSR:
        return c->rcc.csr | c->reset_flags;
    case RCC_SSCGR:
        return 0;
    case RCC_PLLI2SCFGR:
        return 0x20003000;
    }
    int bus = bus_register(reg, RCC_AHB1RSTR);
    if (bus >= 0)
        return c->rcc.reset[bus] & ~(bus == APB2 ? ADC_RESETS : 0);
    bus = bus_register(reg, RCC_AHB1ENR);
    if (bus >= 0)
        return c->rcc.on[bus];
    bus = bus_register(reg, RCC_AHB1LPENR);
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

/* RM 7.2.6: an oscillator that SYSCLK comes from, directly or through the PLL, stays on. */
static bool in_use(const chip *c, int which) {
    uint32_t sws = (c->rcc.cfgr & SWS) >> 2;
    if (sws == SW_PLL)
        return which == O_PLL || which == pll_input(c);
    return which == (sws == SW_HSE ? O_HSE : O_HSI);
}

static void write_cr(nh_part *p, chip *c, uint32_t value) {
    if (value & PLLI2SON)
        refuse(p, "the second PLL (PLLI2SON in RCC_CR)");
    if ((value ^ c->rcc.cr) & HSITRIM)
        refuse(p, "trimming the internal oscillator (HSITRIM in RCC_CR)");
    c->rcc.cr = (c->rcc.cr & ~(HSEBYP | CSSON)) | (value & (HSEBYP | CSSON));
    static const uint8_t which[] = {O_HSI, O_HSE, O_PLL};
    for (int i = 0; i < 3; i++) {
        bool on = value & oscillators[which[i]].on;
        if (!on && oscillator_wanted(c, which[i]) && in_use(c, which[i]))
            nh_fault(p, "the clock that SYSCLK comes from cannot be switched off (RM 7.2.6)");
        else
            oscillator_switch(p, c, which[i], on);
    }
    clocks_update(p, c);
    pads_refresh(p, c); /* a crystal takes its pins */
}

static void write_cfgr(nh_part *p, chip *c, uint32_t value) {
    if ((value & SW) == 3) {
        nh_fault(p, "SW in RCC_CFGR is set to the value 3, which is not allowed (RM 7.3.3)");
        value = (value & ~SW) | (c->rcc.cfgr & SW);
    }
    bool switches = (value ^ c->rcc.cfgr) & SW;
    c->rcc.cfgr = (value & 0xfffffcf3) | (c->rcc.cfgr & SWS);
    if (switches)
        wait_cycle(c, WAIT_SWITCH, c->cycle + SWITCH_CYCLES);
    clocks_update(p, c);
}

/* Blocks whose bits go up are put back to their initial state. */
static void write_resets(nh_part *p, chip *c, int bus, uint32_t value) {
    if (bus == APB2)
        value = (value & ~ADC_RESETS) | (value & BIT(8) ? ADC_RESETS : 0);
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
                 (unsigned)(RCC_AHB1ENR + 4 * bus), (unsigned)(value & ~bus_bits(bus)));
    c->rcc.on[bus] = value & bus_bits(bus);
    blocks_open(p, c);
}

static void rcc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    value = merged(rcc_word(p, c, word), value, reg & 3, bytes);
    int bus = bus_register(word, RCC_AHB1RSTR), on = bus_register(word, RCC_AHB1ENR);
    int asleep = bus_register(word, RCC_AHB1LPENR);
    if (bus >= 0) {
        write_resets(p, c, bus, value & bus_bits(bus) & ~(bus == AHB1 ? NO_RESETS : 0));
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
    case RCC_PLLCFGR:
        if (value != c->rcc.pllcfgr && (c->rcc.cr & PLLON)) {
            nh_fault(p, "RCC_PLLCFGR takes new factors only while the PLL is off (RM 7.3.2)");
            break;
        }
        c->rcc.pllcfgr = value;
        clocks_update(p, c);
        break;
    case RCC_CFGR:
        write_cfgr(p, c, value);
        break;
    case RCC_CIR: /* flags, enables, and bits that clear the flags */
        c->rcc.cir = (c->rcc.cir & (0x3f | CSSF) & ~(value >> 16)) | (value & 0x3f00);
        rcc_irq(p, c);
        break;
    case RCC_BDCR:
        if (value == c->rcc.bdcr)
            break;
        if (!(c->pwr.cr & BIT(8))) {
            nh_fault(p, "RCC_BDCR is written while DBP in PWR_CR protects it (RM 7.3.20)");
            break;
        }
        if ((value & 0x300) == 0x300 && value & BIT(15))
            refuse(p, "RTC with the clock of HSE");
        if (c->rcc.bdcr & 0x300 && (value ^ c->rcc.bdcr) & 0x300 && !(value & BDRST)) {
            nh_fault(p, "RTC gets another clock only after a reset of its domain, BDRST in RCC_BDCR (RM 7.3.20)");
            value = (value & ~0x300u) | (c->rcc.bdcr & 0x300);
        }
        c->rcc.bdcr = (c->rcc.bdcr & 3) | (value & (LSEBYP | 0x300 | RTCEN));
        oscillator_switch(p, c, O_LSE, value & 1);
        if (value & BDRST) {
            oscillator_switch(p, c, O_LSE, false);
            c->rcc.bdcr = BDRST; /* it stays reset until the bit goes */
            rtc_clear(p, c);
            c->regulates = false;
        }
        clocks_update(p, c);
        break;
    case RCC_CSR:
        if (value & RMVF)
            c->reset_flags = 0;
        oscillator_switch(p, c, O_LSI, (value & 1) || c->iwdg.on);
        clocks_update(p, c);
        break;
    case RCC_SSCGR:
        if (value & BIT(31))
            refuse(p, "spreading the clock (SSCGEN in RCC_SSCGR)");
        break;
    case RCC_PLLI2SCFGR: /* means nothing while the second PLL is off */
        break;
    default:
        no_register(p, "RCC", reg);
    }
}

static const block_kind rcc_kind = {.read = rcc_read, .write = rcc_write, .reset = rcc_reset};
