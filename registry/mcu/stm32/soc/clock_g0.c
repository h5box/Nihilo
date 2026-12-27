/* clock_g0.c - what the clocks of an STM32G0 have for themselves: RM0444 chapters 4 and 5, which the
 * citations here mean. clock.c has the rest. */

enum {
    RCC_RSTR = 0x24, /* of the ports; the other buses follow, see bus_register() */
    RCC_ENR = 0x34,
    RCC_SMENR = 0x44,
    RCC_CCIPR = 0x54,
    RCC_BDCR = 0x5c,
    RCC_CSR = 0x60,
};
/* RCC_CR: HSIKERON, HSIDIV and HSEBYP only stand there. */
#define CR_PLAIN (BIT(9) | 7u << 11 | HSEBYP)
#define ICSCR_SHIPPED 0x4000u
#define HSITRIM 0x7f00u
/* RCC_CFGR; there is one divider for both registers of the APB. */
#define SW 7u
enum { SWS_AT = 3, HPRE_AT = 8, PPRE1_AT = 12, PPRE2_AT = 12, CFGR_RESET = 0 };
#define CFGR_PLAIN 0x7f007f07u
static bool mco_reserved(uint32_t cfgr) {
    return (cfgr >> 24 & 7) == 2;
}
static const int8_t system_sources[] = {O_HSI, O_HSE, O_PLL, O_LSI, O_LSE};
/* RCC_PLLCFGR */
#define PLLM 7u
enum { PLLN_MAX = 86 };
#define PLLPEN BIT(16)
#define PLLQEN BIT(24)
#define PLLREN BIT(28)
#define PLLCFGR_PLAIN 0xff3f7f73u
#define CIER_PLAIN 0x3bu

/* What the frequency of the VCO is divided by, 0 while the output is off */
static uint32_t pll_divider(uint32_t r, char which) {
    if (!(r & (which == 'P' ? PLLPEN : which == 'Q' ? PLLQEN : PLLREN)))
        return 0;
    return 1 + (which == 'P' ? r >> 17 & 31 : which == 'Q' ? r >> 25 & 7 : r >> 29);
}

/* 5.4.4: an output that is on divides by 2 or more. */
static bool pll_reserved(uint32_t r) {
    return pll_divider(r, 'P') == 1 || pll_divider(r, 'Q') == 1 || pll_divider(r, 'R') == 1;
}

/* 5.4.1, HSIDIV: what SYSCLK gets of HSI16 */
static uint32_t hsi_divider(const chip *c) {
    return 1u << (c->rcc.cr >> 11 & 7);
}

static uint64_t pll_output(const chip *c, char which);

/* 5.4.21. USART2 and I2C2 of an STM32G031 have only the clock of the bus. */
static uint64_t kernel_fs(const chip *c, int block) {
    uint64_t bus = c->rcc.hclk * bus_cycles(c, block), hsi = oscillator_ready(c, O_HSI) ? c->rcc.period[O_HSI] : 0;
    uint32_t r = c->rcc.ccipr;
    if (block == B_USART1 || block == B_LPUART1) {
        uint32_t code = r >> (block == B_USART1 ? 0 : 10) & 3;
        uint64_t lse = oscillator_ready(c, O_LSE) ? c->rcc.period[O_LSE] : 0;
        return code == 0 ? bus : code == 1 ? c->rcc.sysclk : code == 2 ? hsi : lse;
    }
    if (block == B_I2C1) {
        uint32_t code = r >> 12 & 3;
        return code == 0 ? bus : code == 1 ? c->rcc.sysclk : code == 2 ? hsi : 0;
    }
    if (block == B_ADC1) {
        uint32_t code = r >> 30;
        return code == 0 ? c->rcc.sysclk : code == 1 ? pll_output(c, 'P') : code == 2 ? hsi : 0;
    }
    if (block == B_IWDG)
        return oscillator_ready(c, O_LSI) ? c->rcc.period[O_LSI] : 0;
    return bus;
}

/* Table 36: what the core stands at the present voltage */
static double clock_limit(const chip *c) {
    return c->pwr.range2 ? 16e6 : 64e6;
}

/* Table 13 */
static uint32_t waits_needed(const chip *c, double hertz) {
    if (c->pwr.range2)
        return hertz > 8e6;
    return hertz > 48e6 ? 2 : hertz > 24e6;
}

static const char *range_name(const chip *c) {
    return c->pwr.range2 ? "range 2" : "range 1";
}

/* Register number of a bus in three groups with 4 words each, or -1 */
static int bus_register(uint32_t reg, uint32_t first) {
    return reg >= first && reg - first < 16 ? (int)(reg - first) / 4 : -1;
}
