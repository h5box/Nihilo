/* clock.c - what the clocks of this chip are made from (DS 8.1), and the generators of ticks (DS 8.5). */

static const char *const generator_names[GENERATORS] = {"CLK_GPOUT0", "CLK_GPOUT1", "CLK_GPOUT2", "CLK_GPOUT3",
                                                        "CLK_REF",    "CLK_SYS",    "CLK_PERI",   "CLK_HSTX",
                                                        "CLK_USB",    "CLK_ADC"};

/* What AUXSRC chooses, DS 8.1.7. GPIN stands for all that nobody provides here. */
static int auxiliary(int generator, uint32_t ctrl) {
    static const uint8_t outputs[16] = {PLL_SYS, GPIN,    GPIN,    PLL_USB, GPIN,     ROSC,     XOSC, LPOSC,
                                        CLK_SYS, CLK_USB, CLK_ADC, CLK_REF, CLK_PERI, CLK_HSTX, GPIN, GPIN};
    static const uint8_t others[][8] = {
        {PLL_USB, GPIN, GPIN, GPIN},                            /* CLK_REF */
        {PLL_SYS, PLL_USB, ROSC, XOSC, GPIN, GPIN, GPIN, GPIN}, /* CLK_SYS */
        {CLK_SYS, PLL_SYS, PLL_USB, ROSC, XOSC, GPIN, GPIN, GPIN},
        {CLK_SYS, PLL_SYS, PLL_USB, GPIN, GPIN, GPIN, GPIN, GPIN},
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
    return generator == CLK_SYS ? CLK_REF : from == 0 ? ROSC : from == 2 ? XOSC : LPOSC;
}

/* DS 8.1.7: the bits of the divider that exist; 0 in the whole part is one more than fits. */
static uint32_t divider_bits(int generator) {
    switch (generator) {
    case CLK_REF:
        return 0x00ff0000;
    case CLK_PERI:
    case CLK_HSTX:
        return 0x00030000;
    case CLK_USB:
    case CLK_ADC:
        return 0x000f0000;
    }
    return ~0u;
}

/* What the frequency counter can look at, by FC0_SRC */
static const uint8_t counted_from[] = {NO_CLOCK, PLL_SYS, PLL_USB,  ROSC,    ROSC,    XOSC,     GPIN, GPIN,
                                       CLK_REF,  CLK_SYS, CLK_PERI, CLK_USB, CLK_ADC, CLK_HSTX, LPOSC};

/* DS table 573 and 14.9. That of the crystal is allowed for: `error` */
static void clocks_check(nh_part *p, const chip *c, double error) {
    static const uint8_t which[] = {CLK_SYS, CLK_PERI, CLK_HSTX, CLK_USB, CLK_ADC};
    static const double most[] = {150e6, 150e6, 150e6, 48e6, 48e6};
    for (int i = 0; i < 5; i++) {
        double hertz = hertz_of(c->clk.period[which[i]]) / error;
        if (hertz > most[i] + 1e3)
            nh_fault(p, "%s runs at %.4g MHz, but %.0f MHz are the limit (DS table 573)", generator_names[which[i]],
                     hertz / 1e6, most[i] / 1e6);
    }
}
