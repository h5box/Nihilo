/* clock.c - what the clocks of an AT32M41x have of their own: the PLL (RM 4.1.1), the limits (DS table 14), the wait
 * states of the flash (RM 5.9.1), the additional registers of CRM (RM 4.3.14 to 4.3.18) and how rcc.c calls things. */

/* DS tables 30, 26, 32 and 28. For the PLL there is only the longest time. Nothing says how long LICK takes: as long as
 * the LSI of an STM32F4, an estimate. */
#define HSI_STARTS (800 * NH_NS)
#define HSE_STARTS (1200 * NH_US)
#define PLL_STARTS (200 * NH_US)
#define LSI_STARTS (15 * NH_US)
#define LSE_STARTS (90 * NH_MS)
/* ES 1.2.2: after the program has switched HICK off and on again, HICKSTBL comes earlier than the clock is good. */
#define HSI_SETTLES (10 * NH_US)
#define SAY_HSI_EARLY                                                                                                  \
    "SCLK changes to HICK less than 10 us after it was switched on again, and HICKSTBL comes too early then (ES "      \
    "1.2.2)"

#define SAY_RCC "CRM"
#define SAY_HSE "HEXT"
#define SAY_LSE "LEXT"
#define SAY_UNWATCHED "the crystal of HEXT has stopped and nothing watches it (CFDEN in CRM_CTRL, RM 4.1.4)%s"
#define SAY_GOES_ON ": what a chip does now is not known, here it goes on with HICK"
#define SAY_CRYSTAL_STOPPED "the crystal of HEXT has stopped; the clock fail detector has told the timers and the core"
#define SAY_CLOCK_IN_USE "the clock that SCLK comes from cannot be switched off (RM 4.3.1)"
#define SAY_NO_SUCH_SWITCH "SCLKSEL in CRM_CFG is set to the value 3, which is reserved (RM 4.3.3)"
#define SAY_PLL_RUNS "CRM_PLLCFG takes new factors only while the PLL is off (RM 4.1.1)"
#define SAY_BDCR_PROTECTED "CRM_BPDC is written while BPWEN in PWC_CTRL protects it (RM 4.3.15)"
#define SAY_RTC_FROM_HSE "ERTC with the clock of HEXT"
#define SAY_RTC_CLOCK_STAYS "ERTC gets another clock only after a reset of its domain, BPDRST in CRM_BPDC (RM 4.3.15)"

enum { CRM_PICLKS = 0x68, CRM_PLLRESVD = 0x7c, CRM_MISC1 = 0xa0, CRM_MISC2 = 0xa4 };
#define HICKTRIM (0x3fu << 2)
#define HICKCAL (0xffu << 8)
#define HICK_TO_SCLK BIT(14) /* CRM_MISC1 */
#define AUTO_STEP (3u << 4)  /* CRM_MISC2 */
#define BDCR_MORE (3u << 3)  /* LEXTDRV: how strongly the crystal is driven, which changes nothing here */
#define NO_RESETS 0u
#define LPEN_MEMORIES                                                                                                  \
    (BIT(15) | BIT(16)) /* the flash and the RAM in CRM_AHBLPEN1, which have no enable (RM 4.3.11)                     \
                         */

/* Where PPRE1 and PPRE2 stand in RCC_CFGR */
enum { PPRE1_AT = 10, PPRE2_AT = 13 };
#define CFGR_BITS 0xfffffcf3u

#include "mcu/stm32f4/soc/rcc.c"
#include "mcu/stm32f4/soc/rcc_map.c"

/* RM 4.1.1, "PLL formula". From HICK it gets the 8 MHz behind the divider by 6 (figure 4-1), and so counts Artery's own
 * library. */
static uint64_t pll_input_period(const chip *c) {
    int from = pll_input(c);
    return c->rcc.period[from] * (from == O_HSI ? 6 : 1);
}

/* What HICK and HEXT are divided by on their way to SCLK, RM 4.3.18 */
static uint32_t direct_divider(const chip *c, int which) {
    uint32_t code = which == O_HSE ? c->rcc.misc2 >> 19 & 7 : c->rcc.misc2 >> 16 & 7;
    return (which == O_HSI && !(c->rcc.misc1 & HICK_TO_SCLK) ? 6u : 1u) << code;
}

/* DS table 14, RM 5.9.1. The oscillator's own deviation is allowed for: `error` */
static void clocks_check(nh_part *p, const chip *c, double error) {
    double core = hertz_of(c->rcc.hclk) / error, limit = c->pwr.low ? 150e6 : 180e6, slack = 1e3;
    uint32_t code = c->rcc.misc2 >> 12 & 7, wait = c->flash.psr & 7;
    double three = core / (code < 4 ? 1 : 2u << (code - 4));
    if (core > limit + slack)
        nh_fault(p, "HCLK is %.0f MHz, but with %.1f V from the regulator only %.0f MHz are allowed (DS table 14)",
                 core / 1e6, c->pwr.low ? 1.2 : 1.3, limit / 1e6);
    if (three > 90e6 + slack)
        nh_fault(p, "PCLK3 is %.0f MHz, but 90 MHz are the limit (APB3DIV in CRM_MISC2, DS table 14)", three / 1e6);
    if (core > 32e6 * (wait + 1) + slack)
        nh_fault(p, "HCLK is %.0f MHz, but with %u wait states of the flash only %u MHz are allowed (RM 5.9.1)",
                 core / 1e6, (unsigned)wait, (unsigned)(32 * (wait + 1)));
}

static bool broken(nh_part *p);

/* Brings the clocks in line with the registers and with the oscillators, which are off by some part. */
static void clocks_update(nh_part *p, chip *c) {
    double error = 1 + nh_stimulus(p, STIM_CLOCK_ERROR);
    c->rcc.period[O_HSI] = period_of(48e6 * error);
    c->rcc.period[O_HSE] = broken(p) ? 0 : period_of(nh_param(p, PARAM_HSE));
    c->rcc.period[O_LSE] = period_of(nh_param(p, PARAM_LSE));
    c->rcc.period[O_LSI] = period_of(nh_stimulus(p, STIM_SLOW_CLOCK));
    uint32_t r = c->rcc.pllcfgr, ns = r >> 6 & 511, ms = r & 15, fr = r >> 16 & 7;
    c->rcc.period[O_PLL] = ns ? ((pll_input_period(c) * ms << fr) + ns / 2) / ns : 0;
    uint32_t source = (c->rcc.cfgr & SWS) >> 2;
    int which = source == SW_PLL ? O_PLL : source == SW_HSE ? O_HSE : O_HSI;
    c->rcc.sysclk = c->rcc.period[which] * (which == O_PLL ? 1 : direct_divider(c, which));
    if (c->stopped)
        c->rcc.sysclk = 0;
    else if (!c->rcc.sysclk || (which == O_PLL && !oscillator_ready(c, O_PLL)))
        c->rcc.sysclk = c->rcc.period[O_HSI] * direct_divider(c, O_HSI);
    uint64_t period = c->rcc.hclk = c->rcc.sysclk * ahb_divider(c);
    clocks_check(p, c, which == O_HSE || (which == O_PLL && pll_input(c) == O_HSE) ? 1 : error);
    /* RM 5.9.1 names two buffers that read ahead, but not how much the flash gives at a time, nor what a jump costs. An
     * estimate, with 64 bits at a time as an STM32F1 has them: each word of code pays half of the time for two, and a
     * jump the same. */
    uint32_t wait = (c->flash.psr & 7) / 2;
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

/* RM 4.3.10: both converters have an enable of their own; what they have in common is taken to need any of the two. */
static uint32_t clock_bits(int n) {
    return n == B_ADCCOM ? BIT(8) | BIT(9) : BIT(blocks[n].bit);
}

/* RM 4.1.1 and DS table 32 */
static void pll_check(nh_part *p, const chip *c) {
    uint32_t r = c->rcc.pllcfgr, ms = r & 15, ns = r >> 6 & 511, fr = r >> 16 & 7;
    double input = ms ? hertz_of(pll_input_period(c)) / ms : 0, vco = input * ns;
    if (!ms || ns < 31 || ns > 500 || fr > 5)
        nh_fault(p,
                 "CRM_PLLCFG has PLL_MS = %u, PLL_NS = %u and PLL_FR = %u, but 1 to 15, 31 to 500 and 0 to 5 are "
                 "allowed (RM 4.3.2)",
                 (unsigned)ms, (unsigned)ns, (unsigned)fr);
    else if (input && (input < 2e6 * 0.98 || input > 16e6 * 1.015))
        nh_fault(p, "the PLL gets %.2f MHz behind PLL_MS, but needs 2 to 16 MHz (RM 4.1.1)", input / 1e6);
    else if (input && (vco < 500e6 * 0.98 || vco > 1000e6 * 1.015))
        nh_fault(p, "the PLL runs at %.0f MHz, but has to be from 500 to 1000 MHz (RM 4.1.1)", vco / 1e6);
    else if (input && vco / (1u << fr) < 16e6 * 0.98)
        nh_fault(p, "the PLL gives %.0f MHz, but at least 16 MHz are allowed (DS table 32)", vco / (1u << fr) / 1e6);
}

/* RM table 4-1. HICKCAL, which differs from chip to chip, reads as 0. */
static void rcc_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    uint32_t bdcr = c->rcc.bdcr;
    memset(&c->rcc, 0, sizeof c->rcc);
    c->rcc.cr = 0x20 << 2 | HSION | HSIRDY;
    c->rcc.pllcfgr = 0x00033002;
    c->rcc.cfgr = 0x40000000;
    c->rcc.misc1 = 0x000f1000;
    c->rcc.misc2 = 0x0380500d;
    c->rcc.bdcr = bdcr;
    for (int bus = 0; bus < BUSES; bus++)
        c->rcc.in_sleep[bus] = ~0u;
}

static bool rcc_has_more(uint32_t reg) {
    return reg == CRM_PICLKS || reg == CRM_PLLRESVD || reg == CRM_MISC1 || reg == CRM_MISC2;
}

static uint32_t rcc_reads_more(const chip *c, uint32_t reg) {
    return reg == CRM_PICLKS ? c->rcc.picks : reg == CRM_PLLRESVD ? 4 : reg == CRM_MISC1 ? c->rcc.misc1 : c->rcc.misc2;
}

static void rcc_writes_more(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    if (reg == CRM_PICLKS)
        c->rcc.picks = value & 3u << 24;
    else if (reg == CRM_MISC1)
        c->rcc.misc1 = (value & 0xf00f40ff) | 0x1000;
    else if (reg == CRM_MISC2 && (value & 15) != 13)
        nh_fault(p, "the lowest four bits of CRM_MISC2 have to stay 0xd (RM 4.3.18)");
    else if (reg == CRM_MISC2)
        c->rcc.misc2 = value & 0x03ff703f;
    clocks_update(p, c);
}

static void cr_checks(nh_part *p, const chip *c, uint32_t value) {
    if ((value ^ c->rcc.cr) & HICKTRIM)
        refuse(p, "trimming the internal oscillator (HICKTRIM in CRM_CTRL)");
    if (value & HICKCAL && (c->rcc.misc1 & 0xff) == 0x5a)
        refuse(p, "another calibration of the internal oscillator (HICKCAL in CRM_CTRL)");
}
