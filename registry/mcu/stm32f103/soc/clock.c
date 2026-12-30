/* clock.c - what the clocks of the STM32F103 have of their own: the PLL, the limits, the wait states of the flash
 * (RM 2.3.3), how rcc.c of the STM32F4 calls things, and where the registers of RCC stand (RM 6.3). */

/* DS tables 24, 22, 27 and 25. For the PLL and LSI the longest, the only ones named; LSE at 25 °C,
 * which table 23 has. */
#define HSI_STARTS (2 * NH_US)
#define HSE_STARTS (2 * NH_MS)
#define PLL_STARTS (200 * NH_US)
#define LSI_STARTS (85 * NH_US)
#define LSE_STARTS (2500 * NH_MS)

#define SAY_UNWATCHED "the crystal of HSE has stopped and nothing watches it (CSSON in RCC_CR, RM 6.2.7)%s"
#define SAY_GOES_ON ": what a chip does now is not known, here it goes on with HSI"
#define SAY_CRYSTAL_STOPPED "the crystal of HSE has stopped; the clock security system has told the timers and the core"
#define SAY_HSE "HSE"
#define SAY_LSE "LSE"
#define SAY_RCC "RCC"
#define SAY_CLOCK_IN_USE "the clock that SYSCLK comes from cannot be switched off (RM 6.2.6)"
#define SAY_NO_SUCH_SWITCH "SW in RCC_CFGR is set to the value 3, which is not allowed (RM 6.3.2)"
#define SAY_BDCR_PROTECTED "RCC_BDCR is written while DBP in PWR_CR protects it (RM 6.3.9)"
#define SAY_RTC_FROM_HSE "RTC with the clock of HSE"
#define SAY_RTC_CLOCK_STAYS "RTC gets another clock only after a reset of its domain, BDRST in RCC_BDCR (RM 6.3.9)"

#define HSITRIM (31u << 3) /* of RCC_CR */
#define BDCR_MORE 0u       /* no other bits in RCC_BDCR */
#define SRAMEN BIT(2)      /* RCC_AHBENR */
#define FLITFEN BIT(4)

/* What has a clock but no block here */
#define NO_RESETS (SRAMEN | FLITFEN)

/* RCC_CFGR: where PPRE1 and PPRE2 stand, and the bits that it has */
enum { PPRE1_AT = 8, PPRE2_AT = 11 };
#define CFGR_BITS 0x077ffff3u
#define PLLSRC BIT(16)
#define PLLXTPRE BIT(17)
#define PLLMUL (15u << 18)

#include "mcu/stm32f4/soc/rcc.c"

/* RM 6.3.2: 0000b is 2, and 1111b is 16 as 1110b is */
static uint32_t pll_multiplier(const chip *c) {
    uint32_t code = c->rcc.cfgr >> 18 & 15;
    return code == 15 ? 16 : code + 2;
}

/* RM figure 8: HSI comes in halves, and HSE does with PLLXTPRE. */
static uint32_t pll_divider(const chip *c) {
    return c->rcc.cfgr & PLLSRC && !(c->rcc.cfgr & PLLXTPRE) ? 1 : 2;
}

/* DS table 9, and RM 2.3.3 for the wait states. The oscillator's own deviation is allowed for: `error` */
static void clocks_check(nh_part *p, const chip *c, double error) {
    double core = hertz_of(c->rcc.hclk) / error, system = hertz_of(c->rcc.sysclk) / error, slack = 1e3;
    double one = core / apb_divider(c, APB1);
    uint32_t wait = c->flash.acr & 7;
    if (system > 72e6 + slack)
        nh_fault(p, "SYSCLK is %.0f MHz, but 72 MHz are the limit (DS table 9)", system / 1e6);
    if (one > 36e6 + slack)
        nh_fault(p, "PCLK1 is %.0f MHz, but 36 MHz are the limit (DS table 9)", one / 1e6);
    if (system > 24e6 * (wait + 1) + slack)
        nh_fault(p, "SYSCLK is %.0f MHz, but with %u wait states of the flash only %.0f MHz are allowed (RM 2.3.3)",
                 system / 1e6, (unsigned)wait, 24.0 * (wait + 1));
}

/* Brings the clocks in line with the registers and with the oscillators, which are off by some part. */
static void clocks_update(nh_part *p, chip *c) {
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR);
    c->rcc.period[O_HSI] = period_of(8e6 * error);
    c->rcc.period[O_HSE] = broken(p) ? 0 : period_of(nh_param(p, PARAM_HSE));
    c->rcc.period[O_LSE] = period_of(nh_param(p, PARAM_LSE));
    c->rcc.period[O_LSI] = period_of(nh_stimulus(p, STIM_SLOW_CLOCK));
    uint32_t multiplier = pll_multiplier(c), source = (c->rcc.cfgr & SWS) >> 2;
    c->rcc.period[O_PLL] = (c->rcc.period[pll_input(c)] * pll_divider(c) + multiplier / 2) / multiplier;
    int from = source == SW_PLL ? O_PLL : source == SW_HSE ? O_HSE : O_HSI;
    c->rcc.sysclk = oscillator_ready(c, from) ? c->rcc.period[from] : 0;
    if (!c->rcc.sysclk)
        c->rcc.sysclk = c->rcc.period[O_HSI];
    uint64_t period = c->rcc.hclk = c->rcc.sysclk * ahb_divider(c);
    clocks_check(p, c, from == O_HSE || (from == O_PLL && pll_input(c) == O_HSE) ? 1 : error);
    /* The flash gives two words at a time, and with the prefetch buffer it reads the next two meanwhile (RM 2.3.3), so
     * each word pays half of them, rounded up. An estimate: no document says what a program loses. */
    uint32_t wait = ((c->flash.acr & 7) + 1) / 2;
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

static uint32_t clock_bits(int n) {
    return BIT(blocks[n].bit);
}

/* DS table 27 */
static void pll_check(nh_part *p, const chip *c) {
    double input = hertz_of(c->rcc.period[pll_input(c)]) / pll_divider(c), output = input * pll_multiplier(c);
    if (input && (input < 1e6 * 0.97 || input > 25e6 * 1.03))
        nh_fault(p, "the PLL gets %.2f MHz, but needs 1 to 25 MHz (DS table 27)", input / 1e6);
    else if (input && (output < 16e6 * 0.97 || output > 72e6 * 1.03))
        nh_fault(p, "the PLL gives %.0f MHz, but has to give 16 to 72 MHz (DS table 27)", output / 1e6);
}

static void rcc_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    uint32_t bdcr = c->rcc.bdcr;
    memset(&c->rcc, 0, sizeof c->rcc);
    c->rcc.cr = 16 << 3 | HSION | HSIRDY; /* HSICAL, which differs from chip to chip, reads as 0 */
    c->rcc.on[AHB] = NO_RESETS;
    c->rcc.bdcr = bdcr;
}

static void cr_checks(nh_part *p, const chip *c, uint32_t value) {
    if ((value ^ c->rcc.cr) & HSITRIM)
        refuse(p, "trimming the internal oscillator (HSITRIM in RCC_CR)");
}

/* -------------------------------------------------------------- registers */

enum {
    RCC_CR = 0x00,
    RCC_CFGR = 0x04,
    RCC_CIR = 0x08,
    RCC_APB2RSTR = 0x0c,
    RCC_APB1RSTR = 0x10,
    RCC_AHBENR = 0x14,
    RCC_APB2ENR = 0x18,
    RCC_APB1ENR = 0x1c,
    RCC_BDCR = 0x20,
    RCC_CSR = 0x24,
};

static uint32_t *rcc_register(chip *c, uint32_t reg) {
    switch (reg) {
    case RCC_CR:
        return &c->rcc.cr;
    case RCC_CFGR:
        return &c->rcc.cfgr;
    case RCC_CIR:
        return &c->rcc.cir;
    case RCC_APB2RSTR:
        return &c->rcc.reset[APB2];
    case RCC_APB1RSTR:
        return &c->rcc.reset[APB1];
    case RCC_AHBENR:
        return &c->rcc.on[AHB];
    case RCC_APB2ENR:
        return &c->rcc.on[APB2];
    case RCC_APB1ENR:
        return &c->rcc.on[APB1];
    case RCC_BDCR:
        return &c->rcc.bdcr;
    case RCC_CSR:
        return &c->rcc.csr;
    }
    return NULL;
}

static uint32_t rcc_word(chip *c, uint32_t reg) {
    const uint32_t *word = rcc_register(c, reg);
    return !word ? 0 : reg == RCC_CSR ? *word | c->reset_flags : *word;
}

static uint32_t rcc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    stays(p, c, NEVER);
    if (reg > RCC_CSR + 3)
        no_register(p, SAY_RCC, reg);
    return rcc_word(c, reg & ~3u) >> 8 * (reg & 3) & lanes(bytes);
}

/* RM 6.3.2: what belongs to the PLL is only written while it is off. A program that writes the same again does nothing
 * wrong. */
static void write_f1_cfgr(nh_part *p, chip *c, uint32_t value) {
    uint32_t pll = PLLSRC | PLLXTPRE | PLLMUL;
    if ((value ^ c->rcc.cfgr) & pll && (c->rcc.cr & PLLON)) {
        nh_fault(p, "RCC_CFGR takes another source or factor of the PLL only while the PLL is off (RM 6.3.2)");
        value = (value & ~pll) | (c->rcc.cfgr & pll);
    }
    if (value & BIT(26))
        refuse(p, "a clock at the pin MCO (MCO in RCC_CFGR)");
    c->rcc.pllcfgr = value & PLLSRC ? PLL_FROM_HSE : 0;
    write_cfgr(p, c, value);
}

static void write_f1_enables(nh_part *p, chip *c, int bus, uint32_t value) {
    uint32_t none = value & ~bus_bits(bus);
    if (none)
        nh_fault(p, "a clock is switched on for a block that this chip does not have (RCC_%s, bits 0x%08x)",
                 bus == AHB    ? "AHBENR"
                 : bus == APB2 ? "APB2ENR"
                               : "APB1ENR",
                 (unsigned)none);
    write_enables(p, c, bus, value);
}

static void rcc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    value = merged(rcc_word(c, word), value, reg & 3, bytes);
    switch (word) {
    case RCC_CR:
        write_cr(p, c, value);
        break;
    case RCC_CFGR:
        write_f1_cfgr(p, c, value);
        break;
    case RCC_CIR:
        write_cir(p, c, value);
        break;
    case RCC_APB2RSTR:
        write_resets(p, c, APB2, value & bus_bits(APB2));
        break;
    case RCC_APB1RSTR:
        write_resets(p, c, APB1, value & bus_bits(APB1));
        break;
    case RCC_AHBENR:
        write_f1_enables(p, c, AHB, value);
        break;
    case RCC_APB2ENR:
        write_f1_enables(p, c, APB2, value);
        break;
    case RCC_APB1ENR:
        write_f1_enables(p, c, APB1, value);
        break;
    case RCC_BDCR:
        write_bdcr(p, c, value);
        break;
    case RCC_CSR:
        write_csr(p, c, value);
        break;
    default:
        no_register(p, SAY_RCC, reg);
    }
}

static const block_kind rcc_kind = {.read = rcc_read, .write = rcc_write, .reset = rcc_reset};
