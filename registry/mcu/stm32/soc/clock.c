/* clock.c - oscillators, PLL, the system clock and its dividers (RCC, RM chapter 7), the range of the
 * core's regulator (PWR, RM chapter 6), and the wait states of the flash (RM chapter 3). */

enum {
    RCC_CR = 0x00,
    RCC_ICSCR = 0x04,
    RCC_CFGR = 0x08,
    RCC_PLLCFGR = 0x0c,
    RCC_CIER = 0x18,
    RCC_CIFR = 0x1c,
    RCC_CICR = 0x20,
    RCC_AHB1RSTR = 0x28,
    RCC_AHB1ENR = 0x48,
    RCC_AHB1SMENR = 0x68,
    RCC_CCIPR = 0x88,
    RCC_BDCR = 0x90,
    RCC_CSR = 0x94,
    RCC_CRRCR = 0x98,
    RCC_CCIPR2 = 0x9c,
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
/* RCC_CFGR */
#define SW 3u
#define SWS 0xcu
#define MCOSEL (15u << 24)
enum { SW_HSI = 1, SW_HSE, SW_PLL };
/* RCC_PLLCFGR */
#define PLLPEN BIT(16)
#define PLLQEN BIT(20)
#define PLLREN BIT(24)
/* RCC_BDCR */
#define LSEBYP BIT(2)
#define BDRST BIT(16)
#define RMVF BIT(23) /* of RCC_CSR */

enum { O_HSI, O_HSE, O_PLL, O_HSI48, O_LSI, O_LSE, OSCILLATORS };

/* Where an oscillator is switched on and shows that it is ready, its flag in RCC_CIFR, and how long
 * it takes: DS table 42; table 40 with a crystal of 8 MHz; table 45; table 43; table 44; table 41. */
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
    [O_HSI48] = {RCC_WORD(crrcr), BIT(0), BIT(1), BIT(10), 2500 * NH_NS},
    [O_LSI] = {RCC_WORD(csr), BIT(0), BIT(1), BIT(0), 80 * NH_US},
    [O_LSE] = {RCC_WORD(bdcr), BIT(0), BIT(1), BIT(1), 2 * NH_S},
};

static uint32_t *oscillator_word(chip *c, int which) {
    return (uint32_t *)((char *)c + oscillators[which].word);
}

static bool oscillator_wanted(const chip *c, int which) {
    return *(const uint32_t *)((const char *)c + oscillators[which].word) & oscillators[which].on;
}

static bool oscillator_ready(const chip *c, int which) {
    return *(const uint32_t *)((const char *)c + oscillators[which].word) & oscillators[which].ready;
}

/* Hertz of a crystal that the board has, 0 for none */
static double crystal(nh_part *p, int which) {
    (void)p;
#ifdef PARAM_HSE
    if (which == O_HSE)
        return nh_param(p, PARAM_HSE);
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

/* --------------------------------------------------------------- dividers */

static uint64_t pll_output(const chip *c, char which) {
    uint32_t r = c->rcc.pllcfgr, on = which == 'P' ? PLLPEN : which == 'Q' ? PLLQEN : PLLREN;
    uint32_t p = r >> 27 ? r >> 27 : r >> 17 & 1 ? 17 : 7;
    uint32_t divider = which == 'P' ? p : 2 * ((which == 'Q' ? r >> 21 & 3 : r >> 25 & 3) + 1);
    return r & on && oscillator_ready(c, O_PLL) ? c->rcc.period[O_PLL] * divider : 0;
}

/* RM 7.4.3: HPRE and PPREx */
static uint32_t ahb_divider(const chip *c) {
    static const uint16_t dividers[] = {2, 4, 8, 16, 64, 128, 256, 512};
    uint32_t code = c->rcc.cfgr >> 4 & 15;
    return code < 8 ? 1 : dividers[code - 8];
}

static uint32_t apb_divider(const chip *c, int bus) {
    uint32_t code = c->rcc.cfgr >> (bus == APB2 ? 11 : 8) & 7;
    return code < 4 ? 1 : 2u << (code - 4);
}

static uint32_t bus_cycles(const chip *c, int block) {
    int bus = blocks[block].bus;
    return bus == APB1 || bus == APB1_2 || bus == APB2 ? apb_divider(c, bus) : 1;
}

/* RM 7.2.13: the timers get twice the clock of a bus that is divided. */
static uint32_t timer_cycles(const chip *c, int block) {
    uint32_t divider = bus_cycles(c, block);
    return divider > 1 ? divider / 2 : 1;
}

/* RM 7.4.26. Which field of RCC_CCIPR a block has, and what its values select: 0 is the clock of the
 * bus for the serial ports. */
static uint64_t kernel_fs(const chip *c, int block) {
    uint64_t bus = c->rcc.hclk * bus_cycles(c, block), hsi = oscillator_ready(c, O_HSI) ? c->rcc.period[O_HSI] : 0;
    uint64_t lse = oscillator_ready(c, O_LSE) ? c->rcc.period[O_LSE] : 0;
    uint64_t lsi = oscillator_ready(c, O_LSI) ? c->rcc.period[O_LSI] : 0;
    int field = -1;
    enum { SERIAL, TWO_WIRE } what = SERIAL;
    switch (block) {
    case B_USART1:
        field = 0;
        break;
    case B_USART2:
        field = 2;
        break;
    case B_USART3:
        field = 4;
        break;
    case B_UART4:
        field = 6;
        break;
    case B_LPUART1:
        field = 10;
        break;
    case B_I2C1:
        field = 12;
        what = TWO_WIRE;
        break;
    case B_I2C2:
        field = 14;
        what = TWO_WIRE;
        break;
    case B_I2C3:
        field = 16;
        what = TWO_WIRE;
        break;
    }
    uint32_t r = c->rcc.ccipr;
    if (field >= 0) {
        uint32_t code = r >> field & 3;
        return code == 0 ? bus : code == 1 ? c->rcc.sysclk : code == 2 ? hsi : what == SERIAL ? lse : 0;
    }
    if (block == B_FDCAN1 || block == B_CANRAM) {
        uint32_t code = r >> 24 & 3;
        uint64_t hse = oscillator_ready(c, O_HSE) ? c->rcc.period[O_HSE] : 0;
        return code == 0 ? hse : code == 1 ? pll_output(c, 'Q') : code == 2 ? bus : 0;
    }
    if (block == B_USB || block == B_USBRAM || block == B_RNG) {
        uint32_t code = r >> 26 & 3;
        uint64_t hsi48 = oscillator_ready(c, O_HSI48) ? c->rcc.period[O_HSI48] : 0;
        return code == 0 ? hsi48 : code == 2 ? pll_output(c, 'Q') : 0;
    }
    if (block == B_ADC1 || block == B_ADC2 || block == B_ADC12) {
        uint32_t code = r >> 28 & 3;
        return code == 1 ? pll_output(c, 'P') : code == 2 ? c->rcc.sysclk : 0;
    }
    if (block == B_IWDG)
        return lsi;
    return bus;
}

/* ------------------------------------------------------------- the clocks */

/* RM 6.1.5: what the core stands at the present voltage */
static double clock_limit(const chip *c) {
    return c->pwr.range2 ? 26e6 : c->pwr.cr5 & BIT(8) ? 150e6 : 170e6;
}

/* RM table 9: megahertz that one more wait state allows */
static uint32_t waits_needed(const chip *c, double hertz) {
    double each = c->pwr.range2 ? 12e6 : c->pwr.cr5 & BIT(8) ? 30e6 : 34e6;
    uint32_t n = 0;
    while (hertz > each * (n + 1))
        n++;
    return c->pwr.range2 && n > 1 ? 2 : n;
}

static const char *range_name(const chip *c) {
    return c->pwr.range2 ? "range 2" : c->pwr.cr5 & BIT(8) ? "range 1 normal mode" : "range 1 boost mode";
}

/* Brings the clocks in line with the registers and with the oscillators, which are off by some part. */
static void clocks_update(nh_part *p, chip *c) {
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR);
    c->rcc.period[O_HSI] = period_of(16e6 * error);
    c->rcc.period[O_HSI48] = period_of(48e6 * error * (1 + crs_trim(c)));
    c->rcc.period[O_HSE] = period_of(crystal(p, O_HSE));
    c->rcc.period[O_LSI] = period_of(nh_stimulus(p, STIM_SLOW_CLOCK));
    c->rcc.period[O_LSE] = period_of(crystal(p, O_LSE));
    uint32_t r = c->rcc.pllcfgr, m = (r >> 4 & 15) + 1, multiplier = r >> 8 & 127;
    uint64_t input = c->rcc.period[(r & 3) == 3 ? O_HSE : O_HSI];
    c->rcc.period[O_PLL] = r & 2 && multiplier ? (input * m + multiplier / 2) / multiplier : 0;

    uint32_t source = (c->rcc.cfgr & SWS) >> 2;
    c->rcc.sysclk = source == SW_PLL ? pll_output(c, 'R') : c->rcc.period[source == SW_HSE ? O_HSE : O_HSI];
    if (!c->rcc.sysclk)
        c->rcc.sysclk = c->rcc.period[O_HSI];
    uint64_t period = c->rcc.sysclk * ahb_divider(c);
    /* The oscillator's own deviation is allowed for in the limits. */
    double nominal = source == SW_HSE || (source == SW_PLL && (r & 3) == 3) ? 1 : error;
    double fast = hertz_of(c->rcc.sysclk) / nominal, core = hertz_of(period) / nominal;
    uint32_t wait = c->flash.acr & 15, needed = waits_needed(c, core - 1e3);
    if (fast > clock_limit(c) + 1e3)
        nh_fault(p, "SYSCLK is %.0f MHz, but %s of the regulator allows %.0f MHz (RM 6.1.5)", fast / 1e6, range_name(c),
                 clock_limit(c) / 1e6);
    if (wait < needed)
        nh_fault(p, "HCLK is %.0f MHz, but the flash is set to %u wait states and needs %u in %s (RM table 9)",
                 core / 1e6, (unsigned)wait, (unsigned)needed, range_name(c));
    c->rcc.hclk = period;
    c->rcc.pclk[0] = period * apb_divider(c, APB1);
    c->rcc.pclk[1] = period * apb_divider(c, APB2);
    /* The caches and the prefetch of the flash hide its wait states (DS 3.1), which are only paid while
     * the one for instructions is off (ICEN). What a miss costs is not counted. */
    if (c->flash.acr & BIT(9))
        wait = 0;
    if (wait > NH_WAIT_MAX) {
        refuse(p, "code without the instruction cache of the flash (ICEN in FLASH_ACR) at so many wait states");
        wait = NH_WAIT_MAX;
    }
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

/* Clocks or resets of blocks have changed. */
static void blocks_open(nh_part *p, chip *c) {
    memset(c->open, 0, sizeof c->open);
    for (int n = 0; n < REGISTER_BLOCKS; n++) {
        const block *b = &blocks[n];
        if (b->bus == FREE || (c->rcc.on[b->bus] & ~c->rcc.reset[b->bus] & BIT(b->bit)))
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
    uint32_t to = c->rcc.cfgr & SW;
    if (!oscillator_ready(c, to == SW_PLL ? O_PLL : to == SW_HSE ? O_HSE : O_HSI))
        return;
    if (to == SW_PLL && !pll_output(c, 'R')) {
        nh_fault(p, "SYSCLK is switched to the PLL, whose output R is off (PLLREN, RM 7.4.4)");
        return;
    }
    c->rcc.cfgr = (c->rcc.cfgr & ~SWS) | to << 2;
    clocks_update(p, c);
}

/* DS table 45 */
static void pll_check(nh_part *p, const chip *c) {
    uint32_t r = c->rcc.pllcfgr, multiplier = r >> 8 & 127;
    double input = hertz_of(c->rcc.period[(r & 3) == 3 ? O_HSE : O_HSI]) / ((r >> 4 & 15) + 1),
           vco = input * multiplier;
    double top = c->pwr.range2 ? 128e6 : 344e6;
    if (!(r & 2))
        nh_fault(p, "the PLL is switched on without a clock at its input (PLLSRC in RCC_PLLCFGR)");
    else if (multiplier < 8)
        nh_fault(p, "PLLN is %u, but has to be 8 to 127 (RM 7.4.4)", (unsigned)multiplier);
    else if (input < 2.66e6 * 0.98 || input > 16e6 * 1.02)
        nh_fault(p, "the PLL gets %.2f MHz behind PLLM, but needs 2.66 to 16 MHz (DS table 45)", input / 1e6);
    else if (vco < 96e6 * 0.98 || vco > top * 1.02)
        nh_fault(p, "the PLL runs at %.0f MHz, but has to be from 96 to %.0f MHz (DS table 45)", vco / 1e6, top / 1e6);
}

static void oscillator_due(nh_part *p, chip *c, int which) {
    const oscillator *o = &oscillators[which];
    *oscillator_word(c, which) |= o->ready;
    c->rcc.cifr |= o->flag;
    rcc_irq(p, c);
    if (which == O_HSI || which == O_HSE) {
        uint32_t source = c->rcc.pllcfgr & 3;
        if (oscillator_wanted(c, O_PLL) && source == (which == O_HSI ? 2 : 3))
            wait_time(c, WAIT_PLL, c->now + oscillators[O_PLL].starts);
    }
    clocks_update(p, c);
    wait_cycle(c, WAIT_SWITCH, c->cycle + SWITCH_CYCLES);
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
    nh_time starts = o->starts;
    if (which == O_PLL) {
        clocks_update(p, c);
        pll_check(p, c);
        if (!oscillator_ready(c, (c->rcc.pllcfgr & 3) == 3 ? O_HSE : O_HSI))
            return; /* it begins when its input has come */
    }
    if (which == O_HSE || which == O_LSE) {
        if (!crystal(p, which)) {
            nh_note(p, "%s is switched on, but the board has no crystal for it", which == O_HSE ? "HSE" : "LSE");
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
    c->rcc.icscr = 0x40000000;
    c->rcc.cfgr = SW_HSI << 2 | SW_HSI;
    c->rcc.pllcfgr = 0x00001000;
    c->rcc.on[AHB1] = 0x00000100; /* the interface of the flash */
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

/* Register number of a bus in three groups with 8 words each, or -1 */
static int bus_register(uint32_t reg, uint32_t first) {
    uint32_t n = (reg - first) / 4;
    return reg >= first && n <= APB2 && n != 3 ? (int)n : -1;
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
    case RCC_CCIPR2:
        return 0;
    case RCC_CCIPR:
        return c->rcc.ccipr;
    case RCC_BDCR:
        return c->rcc.bdcr;
    case RCC_CSR:
        return c->rcc.csr | c->reset_flags;
    case RCC_CRRCR:
        return c->rcc.crrcr;
    }
    int bus = bus_register(reg, RCC_AHB1RSTR);
    if (bus >= 0)
        return c->rcc.reset[bus];
    bus = bus_register(reg, RCC_AHB1ENR);
    if (bus >= 0)
        return c->rcc.on[bus];
    bus = bus_register(reg, RCC_AHB1SMENR);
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
    uint32_t sws = (c->rcc.cfgr & SWS) >> 2, source = c->rcc.pllcfgr & 3;
    if (sws == SW_PLL)
        return which == O_PLL || (which == O_HSI && source == 2) || (which == O_HSE && source == 3);
    return which == (sws == SW_HSE ? O_HSE : O_HSI);
}

static void write_cr(nh_part *p, chip *c, uint32_t value) {
    if (value & CSSON)
        refuse(p, "the clock security system (CSSON in RCC_CR)");
    c->rcc.cr = (c->rcc.cr & ~(BIT(9) | HSEBYP)) | (value & (BIT(9) | HSEBYP));
    static const uint8_t which[] = {O_HSI, O_HSE, O_PLL};
    for (int i = 0; i < 3; i++) {
        bool on = value & oscillators[which[i]].on;
        if (!on && oscillator_wanted(c, which[i]) && in_use(c, which[i]))
            nh_fault(p, "the clock that SYSCLK comes from cannot be switched off (RM 7.2.7)");
        else
            oscillator_switch(p, c, which[i], on);
    }
    clocks_update(p, c);
    pads_refresh(p, c); /* a crystal takes its pins */
}

static void write_cfgr(nh_part *p, chip *c, uint32_t value) {
    if (value & MCOSEL)
        refuse(p, "a clock at the pin MCO (MCOSEL in RCC_CFGR)");
    if (!(value & SW))
        nh_fault(p, "SW in RCC_CFGR is set to the reserved value 0 (RM 7.4.3)");
    bool switches = (value ^ c->rcc.cfgr) & SW;
    c->rcc.cfgr = (value & 0x7f003ff3) | (c->rcc.cfgr & SWS);
    if (switches)
        wait_cycle(c, WAIT_SWITCH, c->cycle + SWITCH_CYCLES);
    clocks_update(p, c);
}

static void write_pllcfgr(nh_part *p, chip *c, uint32_t value) {
    uint32_t outputs = PLLPEN | PLLQEN | PLLREN;
    if (((value ^ c->rcc.pllcfgr) & ~outputs) && (c->rcc.cr & PLLON)) {
        nh_fault(p, "RCC_PLLCFGR takes new factors only while the PLL is off (RM 7.4.4)");
        value = (value & outputs) | (c->rcc.pllcfgr & ~outputs);
    }
    if (!(value & PLLREN) && (c->rcc.cfgr & SWS) >> 2 == SW_PLL) {
        nh_fault(p, "the output of the PLL that SYSCLK comes from cannot be switched off (RM 7.4.4)");
        value |= PLLREN;
    }
    if (value >> 27 == 1)
        nh_fault(p, "PLLPDIV in RCC_PLLCFGR is set to the reserved value 1 (RM 7.4.4)");
    c->rcc.pllcfgr = value & 0xff737ff3;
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
                 (unsigned)(RCC_AHB1ENR + 4 * bus), (unsigned)(value & ~bus_bits(bus)));
    c->rcc.on[bus] = value & bus_bits(bus);
    blocks_open(p, c);
}

static void rcc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    value = merged(rcc_word(p, c, word), value, reg & 3, bytes);
    int bus = bus_register(word, RCC_AHB1RSTR), on = bus_register(word, RCC_AHB1ENR);
    int asleep = bus_register(word, RCC_AHB1SMENR);
    if (bus >= 0) {
        write_resets(p, c, bus, value & bus_bits(bus));
        return;
    }
    if (on >= 0) {
        write_enables(p, c, on, value);
        return;
    }
    if (asleep >= 0) {
        if (~value & bus_bits(asleep))
            refuse(p, "a block whose clock stops while the core sleeps (RCC_xSMENR)");
        return;
    }
    switch (word) {
    case RCC_CR:
        write_cr(p, c, value);
        break;
    case RCC_ICSCR:
        if ((value ^ c->rcc.icscr) & 0x7f000000)
            refuse(p, "trimming the internal oscillator (HSITRIM in RCC_ICSCR)");
        break;
    case RCC_CFGR:
        write_cfgr(p, c, value);
        break;
    case RCC_PLLCFGR:
        write_pllcfgr(p, c, value);
        break;
    case RCC_CIER:
        c->rcc.cier = value & 0x63b;
        rcc_irq(p, c);
        break;
    case RCC_CIFR:
        break;
    case RCC_CICR:
        c->rcc.cifr &= ~value;
        rcc_irq(p, c);
        break;
    case RCC_CCIPR:
        c->rcc.ccipr = value;
        clocks_update(p, c);
        break;
    case RCC_BDCR:
        if (!(c->pwr.cr1 & BIT(8)) && value != c->rcc.bdcr) {
            nh_fault(p, "RCC_BDCR is written while DBP in PWR_CR1 protects it (RM 7.4.27)");
            break;
        }
        if (value & 0x03008120)
            refuse(p, "the real-time clock and what else RCC_BDCR switches on beside LSE");
        c->rcc.bdcr = (c->rcc.bdcr & 3) | (value & 0x1c);
        oscillator_switch(p, c, O_LSE, value & 1);
        if (value & BDRST) {
            oscillator_switch(p, c, O_LSE, false);
            c->rcc.bdcr = 0;
        }
        clocks_update(p, c);
        break;
    case RCC_CSR:
        if (value & RMVF)
            c->reset_flags = 0;
        oscillator_switch(p, c, O_LSI, (value & 1) || c->comms.iwdg.on);
        clocks_update(p, c);
        break;
    case RCC_CRRCR:
        oscillator_switch(p, c, O_HSI48, value & 1);
        clocks_update(p, c);
        break;
    default:
        no_register(p, "RCC", reg);
    }
}

static const block_kind rcc_kind = {.read = rcc_read, .write = rcc_write, .reset = rcc_reset};

/* ----------------------------------------------- the flash, RM chapter 3 */

enum { FLASH_ACR = 0x00, FLASH_KEYR = 0x08, FLASH_SR = 0x10, FLASH_CR = 0x14, FLASH_ECCR = 0x18, FLASH_OPTR = 0x20 };
#define FLASH_LOCK BIT(31)
#define FLASH_OPTLOCK BIT(30)
/* RM 3.7.8: as ST delivers the chip */
#define OPTIONS 0xffeff8aau

static void flash_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->flash.acr = 0x00040601;
    c->flash.sr = 0;
    c->flash.cr = FLASH_LOCK | FLASH_OPTLOCK;
}

static uint32_t flash_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t value = 0;
    stays(p, c, NEVER);
    switch (reg & ~3u) {
    case FLASH_ACR:
        value = c->flash.acr;
        break;
    case FLASH_SR:
        value = c->flash.sr;
        break;
    case FLASH_CR:
        value = c->flash.cr;
        break;
    case FLASH_ECCR:
    case FLASH_KEYR:
        break;
    case FLASH_OPTR:
        value = OPTIONS;
        break;
    default:
        no_register(p, "the flash interface", reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void flash_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    if (word == FLASH_ACR) {
        value = merged(c->flash.acr, value, reg & 3, bytes);
        if (value & (BIT(13) | BIT(14)))
            refuse(p, "the flash in power-down (RUN_PD and SLEEP_PD in FLASH_ACR)");
        if ((value & BIT(11) && value & BIT(9)) || (value & BIT(12) && value & BIT(10)))
            nh_fault(p, "a cache of the flash is reset while it is on (RM 3.7.1)");
        c->flash.acr = value & 0x00041f0f;
        clocks_update(p, c);
    } else if (word == FLASH_KEYR || word == FLASH_CR || word == 0x0c || word == FLASH_OPTR) {
        refuse(p, "writing flash");
    } else if (word == FLASH_SR || word == FLASH_ECCR) {
        c->flash.sr &= ~value;
    } else {
        no_register(p, "the flash interface", reg);
    }
}

static const block_kind flash_kind = {.read = flash_read, .write = flash_write, .reset = flash_reset};
