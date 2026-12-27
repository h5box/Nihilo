/* clock_g4.c - what the clocks of an STM32G4 have for themselves; clock.c has the rest. */

enum {
    RCC_RSTR = 0x28, /* of AHB1; the other buses follow, see bus_register() */
    RCC_ENR = 0x48,
    RCC_SMENR = 0x68,
    RCC_CCIPR = 0x88,
    RCC_BDCR = 0x90,
    RCC_CSR = 0x94,
    RCC_CRRCR = 0x98,
    RCC_CCIPR2 = 0x9c,
};
/* RCC_CR: HSIKERON and HSEBYP only stand there. */
#define CR_PLAIN (BIT(9) | HSEBYP)
#define ICSCR_SHIPPED 0x40000000u
#define HSITRIM 0x7f000000u
/* RCC_CFGR */
#define SW 3u
enum { SWS_AT = 2, HPRE_AT = 4, PPRE1_AT = 8, PPRE2_AT = 11, CFGR_RESET = 5 };
#define CFGR_PLAIN 0x7f003ff3u
static bool mco_reserved(uint32_t cfgr) {
    uint32_t source = cfgr >> 24 & 15;
    return source == 2 || source > 8 || (source && (cfgr >> 28 & 7) > 4);
}
static const int8_t system_sources[] = {-1, O_HSI, O_HSE, O_PLL};
/* RCC_PLLCFGR */
#define PLLM 15u
enum { PLLN_MAX = 127 };
#define PLLPEN BIT(16)
#define PLLQEN BIT(20)
#define PLLREN BIT(24)
#define PLLCFGR_PLAIN 0xff737ff3u
#define CIER_PLAIN 0x63bu

/* What the frequency of the VCO is divided by, 0 while the output is off */
static uint32_t pll_divider(uint32_t r, char which) {
    if (!(r & (which == 'P' ? PLLPEN : which == 'Q' ? PLLQEN : PLLREN)))
        return 0;
    if (which == 'P')
        return r >> 27 ? r >> 27 : r >> 17 & 1 ? 17 : 7;
    return 2 * ((which == 'Q' ? r >> 21 & 3 : r >> 25 & 3) + 1);
}

static bool pll_reserved(uint32_t r) {
    return r >> 27 == 1;
}

/* What SYSCLK gets of HSI16 */
static uint32_t hsi_divider(const chip *c) {
    (void)c;
    return 1;
}

static uint64_t pll_output(const chip *c, char which);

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
#ifdef CHIP_IS_BIG
    case B_UART5:
        field = 8;
        break;
#endif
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
#ifdef CHIP_IS_BIG
    if (block == B_I2C4) { /* RM 7.4.30 */
        r = c->rcc.ccipr2;
        field = 0;
        what = TWO_WIRE;
    }
#endif
    if (field >= 0) {
        uint32_t code = r >> field & 3;
        return code == 0 ? bus : code == 1 ? c->rcc.sysclk : code == 2 ? hsi : what == SERIAL ? lse : 0;
    }
    if ((block >= B_FDCAN1 && block < B_FDCAN1 + CANS) || block == B_CANRAM) {
        uint32_t code = r >> 24 & 3;
        uint64_t hse = oscillator_ready(c, O_HSE) ? c->rcc.period[O_HSE] : 0;
        return code == 0 ? hse : code == 1 ? pll_output(c, 'Q') : code == 2 ? bus : 0;
    }
    if (block == B_USB || block == B_USBRAM || block == B_RNG) {
        uint32_t code = r >> 26 & 3;
        uint64_t hsi48 = oscillator_ready(c, O_HSI48) ? c->rcc.period[O_HSI48] : 0;
        return code == 0 ? hsi48 : code == 2 ? pll_output(c, 'Q') : 0;
    }
    if (blocks[block].bus == AHB2 && (blocks[block].bit == 13 || blocks[block].bit == 14)) { /* the converters */
        uint32_t code = r >> (blocks[block].bit == 13 ? 28 : 30) & 3;
        return code == 1 ? pll_output(c, 'P') : code == 2 ? c->rcc.sysclk : 0;
    }
    if (block == B_LPTIM1) {
        uint32_t code = r >> 18 & 3;
        return code == 0 ? bus : code == 1 ? lsi : code == 2 ? hsi : lse;
    }
    if (block == B_IWDG)
        return lsi;
    return bus;
}

/* RM 6.1.5: what the core stands at the present voltage */
static double clock_limit(const chip *c) {
    return c->pwr.range2 ? 26e6 : c->pwr.cr5 & BIT(8) ? 150e6 : 170e6;
}

/* RM table 29: megahertz that one more wait state allows */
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

/* Register number of a bus in three groups with 8 words each, or -1 */
static int bus_register(uint32_t reg, uint32_t first) {
    uint32_t n = (reg - first) / 4;
    return reg >= first && n <= APB2 && n != 3 ? (int)n : -1;
}
