/* clock.c - what the clocks of this chip are made from (DS 2.15), and the ticks of its watchdog (DS 4.7), which the
 * timer counts and which are the reference of SysTick. */

static const char *const generator_names[GENERATORS] = {"clk_gpout0", "clk_gpout1", "clk_gpout2", "clk_gpout3",
                                                        "clk_ref",    "clk_sys",    "clk_peri",   "clk_usb",
                                                        "clk_adc",    "clk_rtc"};

/* What AUXSRC chooses, DS 2.15.7. GPIN stands for all that nobody provides here. */
static int auxiliary(int generator, uint32_t ctrl) {
    static const uint8_t outputs[16] = {PLL_SYS, GPIN,    GPIN,    PLL_USB, ROSC, XOSC, CLK_SYS, CLK_USB,
                                        CLK_ADC, CLK_RTC, CLK_REF, GPIN,    GPIN, GPIN, GPIN,    GPIN};
    static const uint8_t others[][8] = {
        {PLL_USB, GPIN, GPIN, GPIN},                            /* clk_ref */
        {PLL_SYS, PLL_USB, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN}, /* clk_sys */
        {CLK_SYS, PLL_SYS, PLL_USB, ROSC, XOSC, GPIN, GPIN, GPIN},
        {PLL_USB, PLL_SYS, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN},
        {PLL_USB, PLL_SYS, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN},
        {PLL_USB, PLL_SYS, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN},
    };
    if (generator <= GPOUT3)
        return outputs[ctrl >> 5 & 15];
    return others[generator - CLK_REF][ctrl >> 5 & (generator == CLK_REF ? 3 : 7)];
}

/* The two that switch without a glitch, and what SRC chooses */
static int chosen(const chip *c, int generator, uint32_t from) {
    if (from == 1)
        return auxiliary(generator, c->clk.ctrl[generator]);
    return generator == CLK_SYS ? CLK_REF : from == 0 ? ROSC : from == 2 ? XOSC : NO_CLOCK;
}

/* DS 2.15.7: the bits of the divider that exist; 0 in the whole part is one more than fits. clk_peri has none. */
static uint32_t divider_bits(int generator) {
    switch (generator) {
    case CLK_REF:
    case CLK_USB:
    case CLK_ADC:
        return 0x00000300;
    case CLK_PERI:
        return 0;
    }
    return ~0u;
}

/* What the frequency counter can look at, by FC0_SRC */
static const uint8_t counted_from[] = {NO_CLOCK, PLL_SYS, PLL_USB, ROSC,     ROSC,    XOSC,    GPIN,
                                       GPIN,     CLK_REF, CLK_SYS, CLK_PERI, CLK_USB, CLK_ADC, CLK_RTC};

/* DS 2.15.3: 133 MHz, or 200 MHz with the regulator at 1.15 V; the others DS 2.15.1. What the crystal is off by is
 * allowed for: `error` */
static void clocks_check(nh_part *p, const chip *c, double error) {
    static const uint8_t which[] = {CLK_SYS, CLK_PERI, CLK_USB, CLK_ADC};
    double core = (c->regulator.ctrl >> 4 & 15) >= 12 ? 200e6 : 133e6;
    const double most[] = {core, core, 48e6, 48e6};
    for (int i = 0; i < 4; i++) {
        double hertz = hertz_of(c->clk.period[which[i]]) / error;
        if (hertz > most[i] + 1e3)
            nh_fault(p, "%s runs at %.4g MHz, but %.0f MHz are the limit%s (DS 2.15.3)", generator_names[which[i]],
                     hertz / 1e6, most[i] / 1e6, most[i] == 133e6 ? ", and 200 MHz with VSEL in VREG at 1.15 V" : "");
    }
}

/* ----------------------------------------------------------------- ticks */

#define TICK_ENABLE BIT(9)
#define TICK_RUNNING BIT(10)

/* There is one generator for all. That 0 stands for 512 cycles is an assumption. */
static uint64_t ticker_period(const chip *c, int ticker) {
    (void)ticker;
    uint32_t cycles = c->tick & 0x1ff;
    return c->tick & TICK_ENABLE ? c->clk.period[CLK_REF] * (cycles ? cycles : 512) : 0;
}
