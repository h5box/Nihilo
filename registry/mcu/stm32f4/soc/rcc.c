/* rcc.c - oscillators, the system clock and its dividers, resets and enables (RCC, RM chapter 7). The clock.c of each
 * chip has what its PLL makes, which limits hold, how long oscillators take, and the wait states of the flash. */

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
};
/* RCC_CR */
#define HSION BIT(0)
#define HSIRDY BIT(1)
#define HSEON BIT(16)
#define HSERDY BIT(17)
#define HSEBYP BIT(18)
#define CSSON BIT(19)
#define PLLON BIT(24)
#define PLLRDY BIT(25)
/* RCC_CFGR */
#define SW 3u
#define SWS 0xcu
enum { SW_HSI, SW_HSE, SW_PLL };
#define CSSF BIT(7)          /* of RCC_CIR */
#define PLL_FROM_HSE BIT(22) /* PLLSRC in RCC_PLLCFGR */
/* RCC_BDCR and RCC_CSR */
#define LSEBYP BIT(2)
#define RTCEN BIT(15)
#define BDRST BIT(16)
#define RMVF BIT(24)

enum { O_HSI, O_HSE, O_PLL, O_LSI, O_LSE, OSCILLATORS };

/* Where an oscillator is switched on and shows that it is ready, its flag in RCC_CIR, and how long
 * it takes, which the datasheet of the chip says. */
typedef struct oscillator {
    size_t word;
    uint32_t on, ready, flag;
    nh_time starts;
} oscillator;
#define RCC_WORD(name) offsetof(chip, rcc.name)
static const oscillator oscillators[OSCILLATORS] = {
    [O_HSI] = {RCC_WORD(cr), HSION, HSIRDY, BIT(2), HSI_STARTS},
    [O_HSE] = {RCC_WORD(cr), HSEON, HSERDY, BIT(3), HSE_STARTS},
    [O_PLL] = {RCC_WORD(cr), PLLON, PLLRDY, BIT(4), PLL_STARTS},
    [O_LSI] = {RCC_WORD(csr), BIT(0), BIT(1), BIT(0), LSI_STARTS},
    [O_LSE] = {RCC_WORD(bdcr), BIT(0), BIT(1), BIT(1), LSE_STARTS},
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

static bool broken(nh_part *p) {
    double lasts = nh_param(p, PARAM_HSE_LASTS);
    return lasts > 0 && (double)nh_now(p) / NH_S >= lasts;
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
#ifdef HSI_SETTLES
    if (to == SW_HSI && c->now < c->rcc.hsi_settled)
        nh_fault(p, SAY_HSI_EARLY);
#endif
    c->rcc.cfgr = (c->rcc.cfgr & ~SWS) | to << 2;
    clocks_update(p, c);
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
        nh_fault(p, SAY_UNWATCHED, drives ? SAY_GOES_ON : "");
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
    nh_note(p, SAY_CRYSTAL_STOPPED);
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
#ifdef HSI_SETTLES
    if (which == O_HSI)
        c->rcc.hsi_settled = c->now + HSI_SETTLES;
#endif
    if (which == O_PLL) {
        clocks_update(p, c);
        pll_check(p, c);
        if (!oscillator_ready(c, pll_input(c)))
            return; /* it begins when its input has come */
    }
    if ((which == O_LSE || which == O_HSE) && !c->rcc.period[which]) {
        nh_note(p, "%s is switched on, but the board has no crystal for it, or it has broken",
                which == O_HSE ? SAY_HSE : SAY_LSE);
        return;
    }
    wait_time(c, wait, c->now + o->starts);
}

/* ------------------------------------------------------- registers of RCC */

/* RM 7.3.9: ADCRST resets all converters, the bits after it, where the enables of two of them are, do
 * not exist. */
#define ADC_RESETS (BIT(9) | BIT(10))

/* The bits of the resets and enables that belong to a block */
static uint32_t bus_bits(int bus) {
    uint32_t bits = bus == AHB1 ? NO_RESETS : 0;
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
    }
    int bus = bus_register(reg, RCC_AHB1RSTR);
    if (bus >= 0)
        return c->rcc.reset[bus] & ~(bus == APB2 ? ADC_RESETS : 0);
    bus = bus_register(reg, RCC_AHB1ENR);
    if (bus >= 0)
        return c->rcc.on[bus];
    bus = bus_register(reg, RCC_AHB1LPENR);
    if (bus >= 0)
        return c->rcc.in_sleep[bus] & (bus_bits(bus) | (bus == AHB1 ? LPEN_MEMORIES : 0));
    if (rcc_has_more(reg))
        return rcc_reads_more(c, reg);
    no_register(p, SAY_RCC, reg);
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
    cr_checks(p, c, value);
    c->rcc.cr = (c->rcc.cr & ~(HSEBYP | CSSON)) | (value & (HSEBYP | CSSON));
    static const uint8_t which[] = {O_HSI, O_HSE, O_PLL};
    for (int i = 0; i < 3; i++) {
        bool on = value & oscillators[which[i]].on;
        if (!on && oscillator_wanted(c, which[i]) && in_use(c, which[i]))
            nh_fault(p, SAY_CLOCK_IN_USE);
        else
            oscillator_switch(p, c, which[i], on);
    }
    clocks_update(p, c);
    pads_refresh(p, c); /* a crystal takes its pins */
}

static void write_cfgr(nh_part *p, chip *c, uint32_t value) {
    if ((value & SW) == 3) {
        nh_fault(p, SAY_NO_SUCH_SWITCH);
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
        c->rcc.in_sleep[asleep] = value | ~(bus_bits(asleep) | (asleep == AHB1 ? LPEN_MEMORIES : 0));
        return;
    }
    switch (word) {
    case RCC_CR:
        write_cr(p, c, value);
        break;
    case RCC_PLLCFGR:
        if (value != c->rcc.pllcfgr && (c->rcc.cr & PLLON)) {
            nh_fault(p, SAY_PLL_RUNS);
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
            nh_fault(p, SAY_BDCR_PROTECTED);
            break;
        }
        if ((value & 0x300) == 0x300 && value & BIT(15))
            refuse(p, SAY_RTC_FROM_HSE);
        if (c->rcc.bdcr & 0x300 && (value ^ c->rcc.bdcr) & 0x300 && !(value & BDRST)) {
            nh_fault(p, SAY_RTC_CLOCK_STAYS);
            value = (value & ~0x300u) | (c->rcc.bdcr & 0x300);
        }
        c->rcc.bdcr = (c->rcc.bdcr & 3) | (value & (LSEBYP | 0x300 | RTCEN | BDCR_MORE));
        oscillator_switch(p, c, O_LSE, value & 1);
        if (value & BDRST) {
            oscillator_switch(p, c, O_LSE, false);
            c->rcc.bdcr = BDRST; /* it stays reset until the bit goes */
            rtc_clear(p, c);
            backup_clears(c);
        }
        clocks_update(p, c);
        break;
    case RCC_CSR:
        if (value & RMVF)
            c->reset_flags = 0;
        oscillator_switch(p, c, O_LSI, (value & 1) || c->iwdg.on);
        clocks_update(p, c);
        break;
    default:
        if (rcc_has_more(word))
            rcc_writes_more(p, c, word, value);
        else
            no_register(p, SAY_RCC, reg);
    }
}

static const block_kind rcc_kind = {.read = rcc_read, .write = rcc_write, .reset = rcc_reset};
