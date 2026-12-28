/* clock.c - what the clocks of the STM32F405 have of their own: the PLL, the limits, the wait states of the flash
 * (RM 3.5.1) and how rcc.c calls things. */

/* DS tables 34, 32, 36, 35 and 33. For the PLL, 75 to 300 us, a time between. */
#define HSI_STARTS (2200 * NH_NS)
#define HSE_STARTS (2 * NH_MS)
#define PLL_STARTS (150 * NH_US)
#define LSI_STARTS (15 * NH_US)
#define LSE_STARTS (2 * NH_S)

#define SAY_UNWATCHED "the crystal of HSE has stopped and nothing watches it (CSSON in RCC_CR, RM 7.2.7)%s"
#define SAY_GOES_ON ": what a chip does now is not known, here it goes on with HSI"
#define SAY_CRYSTAL_STOPPED "the crystal of HSE has stopped; the clock security system has told the timers and the core"
#define SAY_HSE "HSE"
#define SAY_LSE "LSE"
#define SAY_RCC "RCC"
#define SAY_CLOCK_IN_USE "the clock that SYSCLK comes from cannot be switched off (RM 7.2.6)"
#define SAY_NO_SUCH_SWITCH "SW in RCC_CFGR is set to the value 3, which is not allowed (RM 7.3.3)"
#define SAY_PLL_RUNS "RCC_PLLCFGR takes new factors only while the PLL is off (RM 7.3.2)"
#define SAY_BDCR_PROTECTED "RCC_BDCR is written while DBP in PWR_CR protects it (RM 7.3.20)"
#define SAY_RTC_FROM_HSE "RTC with the clock of HSE"
#define SAY_RTC_CLOCK_STAYS "RTC gets another clock only after a reset of its domain, BDRST in RCC_BDCR (RM 7.3.20)"

#define HSITRIM (31u << 3) /* of RCC_CR */
#define PLLI2SON BIT(26)
#define CCMDATARAMEN BIT(20) /* RCC_AHB1ENR */
#define BDCR_MORE 0u         /* no other bits in RCC_BDCR */
enum { RCC_SSCGR = 0x80, RCC_PLLI2SCFGR = 0x84 };

/* What has a clock but no reset */
#define NO_RESETS (CCMDATARAMEN | BIT(18))          /* and BKPSRAM */
#define LPEN_MEMORIES (BIT(15) | BIT(16) | BIT(17)) /* the flash and both SRAMs, which have no enable (RM 7.3.15) */

/* RCC_CFGR: where PPRE1 and PPRE2 stand, and the bits that it has */
enum { PPRE1_AT = 10, PPRE2_AT = 13 };
#define CFGR_BITS 0xfffffcf3u

#include "rcc.c"
#include "rcc_map.c"

/* RM 7.3.2: the output for SYSCLK is VCO / PLLP. */
static uint64_t pll_output(const chip *c) {
    return oscillator_ready(c, O_PLL) ? c->rcc.period[O_PLL] * 2 * ((c->rcc.pllcfgr >> 16 & 3) + 1) : 0;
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

static bool rcc_has_more(uint32_t reg) {
    return reg == RCC_SSCGR || reg == RCC_PLLI2SCFGR;
}

static uint32_t rcc_reads_more(const chip *c, uint32_t reg) {
    (void)c;
    return reg == RCC_SSCGR ? 0 : 0x20003000;
}

/* RCC_PLLI2SCFGR means nothing while the second PLL is off. */
static void rcc_writes_more(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    (void)c;
    if (reg == RCC_SSCGR && value & BIT(31))
        refuse(p, "spreading the clock (SSCGEN in RCC_SSCGR)");
}

static void cr_checks(nh_part *p, const chip *c, uint32_t value) {
    if (value & PLLI2SON)
        refuse(p, "the second PLL (PLLI2SON in RCC_CR)");
    if ((value ^ c->rcc.cr) & HSITRIM)
        refuse(p, "trimming the internal oscillator (HSITRIM in RCC_CR)");
}
