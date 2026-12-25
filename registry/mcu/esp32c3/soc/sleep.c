/* sleep.c - the timer of the RTC and the mode Light-sleep (TRM chapter 9).
 *
 * How a program gets there and what the crystal needs afterwards is as in ESP-IDF 5.3 (rtc_sleep.c). Known is what the
 * chip draws with the settings of that program, so others are refused; so is Deep-sleep, which ends in a reset. */

enum { WAKE_GPIO = 4, WAKE_TIMER = 8 }; /* TRM table 9.4-2 */

/* Datasheet table 5-9 says 130 uA with VDD_SPI off. A flash that waits with its supply on draws some 15 uA more, which
 * is an estimate: the datasheet does not name the one in the module. */
#define LIGHT_SLEEP_AMPS (130e-6 + 15e-6)
/* What an input takes that hangs between the levels: five free pins, measured with one chip, docs/TRUTH.md */
#define FREE_INPUT_AMPS 90e-6

static double sleep_amps(nh_part *p, const chip *c) {
    double amps = LIGHT_SLEEP_AMPS;
    for (int pad = 0; pad < PADS; pad++)
        if (BONDED & BIT(pad) && (c->mux[MUX_PAD + pad] & (FUN_IE | FUN_WPU | FUN_WPD)) == FUN_IE &&
            c->drive[pad] == NH_Z && !(c->port.attached && (pad == DM_PAD || pad == DP_PAD)) &&
            !nh_wired(p, pin_of_pad[pad]))
            amps += FREE_INPUT_AMPS;
    return amps;
}

/* What of the sources that a program has chosen asks at this moment */
static uint32_t wakers(const chip *c) {
    uint32_t set = c->rtc[RTC_INT_RAW] & RTC_INT_TIMER ? WAKE_TIMER : 0;
    for (int pad = 0; pad < PADS; pad++) {
        uint32_t conf = c->gpio[GPIO_PIN + pad], type = conf >> 7 & 7;
        if (conf & PIN_WAKEUP && ((type == 4 && !(c->seen >> pad & 1)) || (type == 5 && c->seen >> pad & 1)))
            set |= WAKE_GPIO;
    }
    return set;
}

typedef struct wanted {
    uint32_t at, mask, value;
    const char *name;
} wanted;

static void sleep_settings(nh_part *p, const chip *c) {
    static const wanted set[] = {
        {RTC_OPTIONS0, XTL_FORCE_PU, 0, "a sleep in which the crystal goes on (RTC_CNTL_XTL_FORCE_PU)"},
        {RTC_CLK_CONF, BIT(28) | BIT(26) | BIT(16), 0, "a sleep in which clocks go on (RTC_CNTL_CLK_CONF_REG)"},
        {RTC_DIG_PWC, BIT(17) | BIT(11), BIT(17) | BIT(11), "a sleep in which the radio has a supply"},
        {RTC_DIG_PWC, 31u << 27, 0, "a sleep in which the digital part goes off (RTC_CNTL_DIG_PWC_REG)"},
        {RTC_DIG_PWC, BIT(16) | BIT(4), BIT(16) | BIT(4),
         "a sleep in which nothing keeps the memories on (RTC_CNTL_LSLP_MEM_FORCE_PU, RTC_CNTL_FASTMEM_FORCE_LPU)"},
        {RTC_DIG_ISO, BIT(28) | BIT(22), BIT(28) | BIT(22), "a radio without a supply that is not isolated"},
        {RTC_SDIO_CONF, BIT(22) | BIT(21), 0, "a sleep in which the flash goes off (RTC_CNTL_SDIO_PD_EN)"},
        {RTC_BIAS_CONF, 0x3ffc1ff, 5u << 18 | BIT(16) | BIT(14) | BIT(8) | 254,
         "a sleep with these RTC_CNTL_BIAS_CONF"},
        {RTC_REGULATOR, BIT(31) | BIT(29) | BIT(28), BIT(31) | BIT(28), "a sleep with these settings of the regulator"},
        {RTC_ANA_CONF, BIT(18), 0, "a sleep that resets the analog registers (RTC_CNTL_I2C_RESET_POR_FORCE_PD)"},
    };
    for (size_t i = 0; i < sizeof set / sizeof set[0]; i++)
        if ((c->rtc[set[i].at] & set[i].mask) != set[i].value)
            refuse(p, set[i].name);
    if ((c->regulators[5] & 31) != 5 || (c->regulators[7] & 31) != 5 || c->regulators[13] & 12)
        refuse(p, "a sleep with other voltages than the 0.6 V of ESP-IDF");
    if (c->syscon[SYSCON_POWER_UP])
        refuse(p, "a sleep in which the memories work on (SYSCON_MEM_POWER_UP_REG)");
}

/* Their clocks stop, and what comes of it on the wires nobody knows. */
static void sleep_rests(nh_part *p, const chip *c) {
    for (int n = 0; n < 2; n++)
        if (c->uarts[n].sending || c->uarts[n].tx_count)
            nh_fault(p, "UART%d is still sending when the chip goes to sleep", n);
    static const struct {
        uint8_t wait;
        const char *name;
    } busy[] = {{WAIT_ADC, "the ADC"},
                {WAIT_SPI2, "SPI2"},
                {WAIT_RMT, "the RMT"},
                {WAIT_SPI1, "SPI1"},
                {WAIT_FLASH, "the flash"}};
    for (size_t i = 0; i < sizeof busy / sizeof busy[0]; i++)
        if (c->due[busy[i].wait] != NEVER)
            nh_fault(p, "%s is still at work when the chip goes to sleep", busy[i].name);
    if (c->twai.attached)
        nh_fault(p, "the CAN controller is on the bus when the chip goes to sleep");
    if (c->port.attached)
        nh_fault(p,
                 "D+ of the USB port is pulled up when the chip goes to sleep: a computer takes it for a device that "
                 "answers no more, and finds it again only when it was unplugged");
    if (from_pll(c))
        nh_fault(p, "the core runs from the PLL when the chip goes to sleep, which goes off");
}

static bool own_clock(int wait) {
    return wait == WAIT_RWDT || wait == WAIT_SWD || wait == WAIT_RTC_TIMER || wait == WAIT_CORE;
}

/* In core_look(): the registers of the core are up to date. */
static void sleep_begin(nh_part *p, chip *c) {
    uint32_t chosen = c->rtc[RTC_WAKEUP_STATE] >> 15, rejects = c->rtc[RTC_REJECT_CONF];
    c->dozing = false;
    c->rtc[RTC_STATE0] &= ~SLEEP_EN;
    if (rejects & LIGHT_REJECT_EN && rejects >> 12 & 0x3ffff & wakers(c)) {
        c->rtc[RTC_REJECT_CAUSE] = rejects >> 12 & 0x3ffff & wakers(c);
        c->rtc[RTC_INT_RAW] |= RTC_INT_REJECT;
        rtc_irqs(c);
        return;
    }
    sleep_settings(p, c);
    sleep_rests(p, c);
    c->mpccr = cycles(c);
    c->sleep = HALTED;
    c->cpu.asleep = 1;
    c->dozes = DOZING;
    c->dozed = c->now;
    for (int i = 0; i < WAITS; i++) {
        c->held[i] = own_clock(i) ? NEVER : c->due[i];
        if (!own_clock(i))
            wait_for(c, i, NEVER);
    }
    uarts_wire(p, c);
    supply_current(p, c);
    if (chosen & wakers(c))
        sleep_look(c);
}

/* The crystal has to swing again. ESP-IDF counts its time, that of the fast oscillator and 5 periods more. */
static void sleep_look(chip *c) {
    if (c->dozes != DOZING || !(c->rtc[RTC_WAKEUP_STATE] >> 15 & wakers(c)))
        return;
    c->rtc[RTC_WAKEUP_CAUSE] = c->rtc[RTC_WAKEUP_STATE] >> 15 & wakers(c);
    c->dozes = RISING;
    uint32_t waits = c->rtc[RTC_TIMER1];
    wait_for(c, WAIT_RISE, c->now + ((waits >> 14 & 0x3ff) + (waits >> 6 & 0xff) + 5) * c->slow_tick);
}

/* Everything with the crystal behind it goes on where it was. */
static void sleep_ends(nh_part *p, chip *c) {
    nh_time gone = c->now - c->dozed;
    c->dozes = NO_DOZE;
    for (int i = 0; i < WAITS; i++)
        if (c->held[i] != NEVER)
            wait_for(c, i, c->held[i] + gone);
    c->systimer.since[0] += gone, c->systimer.since[1] += gone;
    c->mwdt[0].since += gone, c->mwdt[1].since += gone;
    c->timers[0].since += gone, c->timers[1].since += gone;
    for (int n = 0; n < LEDC_TIMERS; n++)
        c->ledc.timers[n].since += gone, c->ledc.timers[n].end += gone;
    c->sleep = AWAKE;
    c->counted_at = c->now;
    c->rtc[RTC_INT_RAW] |= RTC_INT_WAKEUP;
    c->gpio_was = c->seen; /* nobody saw the edges */
    seen_changed(p, c);
    uarts_wire(p, c);
    rtc_irqs(c);
    supply_current(p, c);
    core_check(c);
    nh_core_resume(p, 0);
}

static void rtc_timer_due(chip *c) {
    c->rtc[RTC_INT_RAW] |= RTC_INT_TIMER;
    rtc_irqs(c);
    sleep_look(c);
}
