/* time.c - system timer (TRM chapter 10), watchdogs (chapter 12) and the measurement of the slow
 * oscillator (11.2.5). */

/* ----------------------------------------------------------- system timer */

#define SYSTIMER_PS 62500u /* 16 MHz, TRM 10.4.1 */
#define COUNT_MASK (BIT64(52) - 1)

/* Offsets / 4 */
enum {
    ST_CONF,
    ST_OP,                   /* of unit 0 and 1 */
    ST_LOAD_HI = 0x0c / 4,   /* and so on: high and low for both units */
    ST_TARGET_HI = 0x1c / 4, /* and so on: high and low for the three targets */
    ST_TARGET_CONF = 0x34 / 4,
    ST_VALUE_HI = 0x40 / 4,
    ST_COMP_LOAD = 0x50 / 4,
    ST_UNIT_LOAD = 0x5c / 4,
    ST_ENA = 0x64 / 4,
    ST_RAW,
    ST_CLR,
    ST_ST,
};
#define ST_UPDATE BIT(30)
#define ST_VALID BIT(29)
/* From the request to the edge at which a value may be read: with 50 to 150 ns hal_micros() takes the 55 cycles of a
 * real chip. */
#define VALID_AFTER 100000
#define PERIOD_MODE BIT(30)
#define UNIT_SEL BIT(31)
#define UNIT_ON(n) BIT(30 - (n))
#define TARGET_ON(n) BIT(24 - (n))

static const reg systimer_regs[] = {
    {ST_OP, 2, SHOWN, 0, ST_UPDATE | ST_VALID, "SYSTIMER_UNITn_OP_REG"},
    {ST_VALUE_HI, 4, PLAIN, 0, 0, "SYSTIMER_UNITn_VALUE_REG"},
    {ST_CONF, 1, PLAIN, 0x46000000, 0xffc00000, "SYSTIMER_CONF_REG"},
    {ST_LOAD_HI, 4, PLAIN, 0, ~0u, "SYSTIMER_UNITn_LOAD_REG"},
    {ST_TARGET_HI, 6, PLAIN, 0, ~0u, "SYSTIMER_TARGETn_REG"},
    {ST_TARGET_CONF, 3, PLAIN, 0, 0x3ffffff | PERIOD_MODE | UNIT_SEL, "SYSTIMER_TARGETn_CONF_REG"},
    {ST_COMP_LOAD, 3, ACTS, 0, 1, "SYSTIMER_COMPn_LOAD_REG"},
    {ST_UNIT_LOAD, 2, ACTS, 0, 1, "SYSTIMER_UNITn_LOAD_REG"},
    {ST_ENA, 1, PLAIN, 0, 7, "SYSTIMER_INT_ENA_REG"},
    {ST_RAW, 1, PLAIN, 0, 0, "SYSTIMER_INT_RAW_REG"},
    {ST_CLR, 1, ACTS, 0, ~0u, "SYSTIMER_INT_CLR_REG"},
    {ST_ST, 1, SHOWN, 0, 0, "SYSTIMER_INT_ST_REG"},
};

static bool unit_counts(const chip *c, int unit) {
    return c->systimer.r[ST_CONF] & UNIT_ON(unit);
}

static uint64_t unit_count(const chip *c, int unit) {
    uint64_t more = unit_counts(c, unit) ? (c->now - c->systimer.since[unit]) / SYSTIMER_PS : 0;
    return (c->systimer.count[unit] + more) & COUNT_MASK;
}

/* The 16 MHz are made from the crystal of 40 MHz, so that their edges lie two and three of its periods apart. */
static nh_time systimer_edge(nh_time from) {
    nh_time pair = from / (2 * SYSTIMER_PS) * (2 * SYSTIMER_PS), into = from - pair;
    return pair + (into == 0 ? 0 : into <= 50000 ? 50000 : 2 * SYSTIMER_PS);
}

static uint32_t systimer_reads(const chip *c, uint32_t at) {
    if (at - ST_OP < 2)
        return c->systimer.valid[at - ST_OP] <= c->now ? ST_VALID : 0;
    return c->systimer.r[ST_RAW] & c->systimer.r[ST_ENA];
}

static int unit_of_target(const chip *c, int n) {
    return c->systimer.r[ST_TARGET_CONF + n] >> 31;
}

static void systimer_plan(chip *c, int n) {
    int unit = unit_of_target(c, n);
    nh_time when = NEVER;
    if (c->systimer.r[ST_CONF] & TARGET_ON(n) && unit_counts(c, unit)) {
        /* TRM table 10.4-2: one that has gone by raises its alarm at once. */
        uint64_t target = c->systimer.target[n], count = c->systimer.count[unit];
        when = target <= count ? c->now : c->systimer.since[unit] + (target - count) * SYSTIMER_PS;
        if (when < c->now)
            when = c->now;
    }
    wait_for(c, WAIT_SYSTIMER + n, when);
}

static void systimer_irqs(chip *c) {
    uint32_t on = c->systimer.r[ST_RAW] & c->systimer.r[ST_ENA];
    for (int n = 0; n < 3; n++)
        source(c, SOURCE_SYSTIMER + n, on >> n & 1);
}

static void systimer_due(chip *c, int n) {
    uint32_t conf = c->systimer.r[ST_TARGET_CONF + n];
    c->systimer.r[ST_RAW] |= BIT(n);
    if (conf & PERIOD_MODE && c->systimer.length[n]) {
        c->systimer.target[n] += c->systimer.length[n];
        systimer_plan(c, n);
    }
    systimer_irqs(c);
}

/* TRM 10.5.3: where the periods begin. The manual sets the mode after it has loaded the length. */
static void periods_begin(nh_part *p, chip *c, int n) {
    if (!c->systimer.length[n])
        nh_fault(p, "target %d of the system timer has a period of 0", n);
    c->systimer.target[n] = unit_count(c, unit_of_target(c, n)) + c->systimer.length[n];
}

/* TRM 10.5.2 and 10.5.3: the settings of a target come into force with this. */
static void target_load(nh_part *p, chip *c, int n) {
    uint32_t conf = c->systimer.r[ST_TARGET_CONF + n], *target = &c->systimer.r[ST_TARGET_HI + 2 * n];
    c->systimer.length[n] = conf & 0x3ffffff;
    if (conf & PERIOD_MODE) {
        periods_begin(p, c, n);
    } else {
        c->systimer.target[n] = ((uint64_t)target[0] << 32 | target[1]) & COUNT_MASK;
    }
}

static void unit_set(chip *c, int unit, uint64_t count) {
    c->systimer.count[unit] = count;
    c->systimer.since[unit] = c->now;
}

static void systimer_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->systimer.r;
    if (at == ST_CONF) {
        for (int unit = 0; unit < 2; unit++) {
            if (!((old ^ value) & UNIT_ON(unit)))
                continue;
            r[at] = old;
            unit_set(c, unit, unit_count(c, unit));
            r[at] = value;
        }
    } else if (at - ST_OP < 2) {
        int unit = (int)(at - ST_OP);
        r[at] = old;
        if (value & ST_UPDATE) { /* TRM 10.5.1 */
            uint64_t count = unit_count(c, unit);
            r[ST_VALUE_HI + 2 * unit] = (uint32_t)(count >> 32);
            r[ST_VALUE_HI + 2 * unit + 1] = (uint32_t)count;
            c->systimer.valid[unit] = systimer_edge(c->now + VALID_AFTER);
            r[at] = 0;
        }
        return;
    } else if (at - ST_TARGET_CONF < 3) {
        if (~old & value & PERIOD_MODE)
            periods_begin(p, c, (int)(at - ST_TARGET_CONF));
    } else if (at - ST_COMP_LOAD < 3) {
        target_load(p, c, (int)(at - ST_COMP_LOAD));
    } else if (at - ST_UNIT_LOAD < 2) {
        uint32_t *load = &r[ST_LOAD_HI + 2 * (at - ST_UNIT_LOAD)];
        unit_set(c, (int)(at - ST_UNIT_LOAD), ((uint64_t)load[0] << 32 | load[1]) & COUNT_MASK);
    } else if (at == ST_CLR) {
        r[ST_RAW] &= ~value;
        systimer_irqs(c);
        return;
    } else if (at == ST_ENA) {
        systimer_irqs(c);
        return;
    }
    for (int n = 0; n < 3; n++)
        systimer_plan(c, n);
}

static void systimer_reset(chip *c) {
    memset(c->systimer.count, 0, sizeof c->systimer.count);
    memset(c->systimer.target, 0, sizeof c->systimer.target);
    memset(c->systimer.length, 0, sizeof c->systimer.length);
    unit_set(c, 0, 0);
    unit_set(c, 1, 0);
    for (int n = 0; n < 3; n++)
        systimer_plan(c, n);
    systimer_irqs(c);
}

/* ----------------------------------------------------------- timer groups */

/* Offsets / 4 */
enum {
    TG_WDTCONFIG0 = 0x48 / 4,
    TG_WDTCONFIG1,
    TG_WDTCONFIG2,
    TG_WDTFEED = 0x60 / 4,
    TG_WDTWPROTECT,
    TG_RTCCALICFG,
    TG_RTCCALICFG1,
    TG_INT_ENA,
    TG_INT_RAW,
    TG_INT_ST,
    TG_INT_CLR,
    TG_REGCLK = 0xfc / 4,
};
#define WDT_KEY 0x50d83aa1u
#define TG_WDT_FLASHBOOT BIT(14)
#define TG_WDT_USE_XTAL BIT(21)
#define TG_WDT_UPDATE BIT(22)
#define WDT_EN BIT(31)
#define TG_INT_WDT BIT(1)
#define CALI_CYCLING BIT(12)
#define CALI_RDY BIT(15)
#define CALI_START BIT(31)

/* The timers themselves are left out. */
#define TG_WDTCONFIG0_CAN (TG_WDT_FLASHBOOT | 63 << 15 | TG_WDT_USE_XTAL | TG_WDT_UPDATE | 0xff800000)
static const reg timg_regs[] = {
    {TG_WDTCONFIG0, 1, PLAIN, 0x4c000, TG_WDTCONFIG0_CAN, "TIMG_WDTCONFIG0_REG"},
    {TG_WDTCONFIG1, 1, PLAIN, 0x10000, 0xffff0001, "TIMG_WDTCONFIG1_REG"},
    {TG_WDTCONFIG2, 1, PLAIN, 26000000, ~0u, "TIMG_WDTCONFIG2_REG"},
    {TG_WDTCONFIG2 + 1, 1, PLAIN, 0x7ffffff, ~0u, "TIMG_WDTCONFIG3_REG"},
    {TG_WDTCONFIG2 + 2, 2, PLAIN, 0xfffff, ~0u, "TIMG_WDTCONFIG4_REG"},
    {TG_WDTFEED, 1, ACTS, 0, ~0u, "TIMG_WDTFEED_REG"},
    {TG_WDTWPROTECT, 1, PLAIN, WDT_KEY, ~0u, "TIMG_WDTWPROTECT_REG"},
    {TG_RTCCALICFG, 1, PLAIN, 0x13000, 0xffff7000, "TIMG_RTCCALICFG_REG"},
    {TG_RTCCALICFG1, 1, PLAIN, 0, 0, "TIMG_RTCCALICFG1_REG"},
    {TG_INT_ENA, 1, PLAIN, 0, TG_INT_WDT, "TIMG_INT_ENA_TIMERS_REG"},
    {TG_INT_RAW, 1, PLAIN, 0, 0, "TIMG_INT_RAW_TIMERS_REG"},
    {TG_INT_ST, 1, SHOWN, 0, 0, "TIMG_INT_ST_TIMERS_REG"},
    {TG_INT_CLR, 1, ACTS, 0, ~0u, "TIMG_INT_CLR_TIMERS_REG"},
    {TG_REGCLK, 1, PLAIN, 0x60000000, BIT(31), "TIMG_REGCLK_REG"},
};

/* ------------------------------------------------------------- watchdogs */

/* What the stage of a watchdog does: the numbers of the RTC's, TRM register 9.31. That of a timer
 * group has no 4, and its 3 is what the other calls 3 as well. */
enum { STAGE_OFF, STAGE_INTERRUPT, STAGE_CPU, STAGE_CORE, STAGE_SYSTEM };

static nh_time ticks_time(nh_time tick, uint64_t count) {
    return count > NEVER / 2 / tick ? NEVER / 2 : count * tick;
}

/* The end of the stage, or NEVER. */
static nh_time mwdt_end(const chip *c, int n) {
    const uint32_t *r = c->timg[n];
    if (!(r[TG_WDTCONFIG0] & (WDT_EN | (n ? 0 : TG_WDT_FLASHBOOT))))
        return NEVER;
    nh_time tick = r[TG_WDTCONFIG0] & TG_WDT_USE_XTAL ? XTAL_PS : apb_period(c);
    uint32_t prescale = r[TG_WDTCONFIG1] >> 16;
    return c->mwdt[n].since + ticks_time(tick * (prescale ? prescale : 0x10000), r[TG_WDTCONFIG2 + c->mwdt[n].stage]);
}

/* Offsets / 4 in RTC_CNTL */
enum {
    RTC_OPTIONS0,
    RTC_RESET_STATE = 0x38 / 4,
    RTC_INT_ENA = 0x40 / 4,
    RTC_INT_RAW,
    RTC_INT_ST,
    RTC_INT_CLR,
    RTC_STORE = 0x50 / 4,
    RTC_WDTCONFIG0 = 0x90 / 4,
    RTC_WDTCONFIG1,
    RTC_WDTFEED = 0xa4 / 4,
    RTC_WDTWPROTECT,
    RTC_SWD_CONF,
    RTC_SWD_WPROTECT,
    RTC_STORE4 = 0xb8 / 4,
};
#define RTC_WDT_FLASHBOOT BIT(12)
#define SWD_KEY 0x8f1d312au
#define SWD_FLAG BIT(0)
#define SWD_FLAG_CLR BIT(28)
#define SWD_FEED BIT(29)
#define SWD_DISABLE BIT(30)
#define SWD_AUTO_FEED BIT(31)
#define RTC_INT_WDT BIT(3)

/* TRM 12.3: "slightly less than one second" */
#define SWD_TIME (950 * NH_MS)

/* TRM 12.2.2.2: stage 0 lasts twice its number with the eFuse as shipped. */
static nh_time rwdt_end(const chip *c) {
    const uint32_t *r = c->rtc;
    if (!(r[RTC_WDTCONFIG0] & (WDT_EN | RTC_WDT_FLASHBOOT)))
        return NEVER;
    uint64_t count = r[RTC_WDTCONFIG1 + c->rwdt.stage];
    return c->rwdt.since + ticks_time(c->slow_tick, c->rwdt.stage ? count : 2 * count);
}

static void watchdogs_plan(chip *c) {
    /* Those of the start from the flash, which end when it has succeeded, are not the program's. */
    uint32_t on = c->timg[0][TG_WDTCONFIG0] | c->timg[1][TG_WDTCONFIG0] | c->rtc[RTC_WDTCONFIG0];
    c->cpu.watched |= (on & WDT_EN) != 0;
    wait_for(c, WAIT_MWDT, mwdt_end(c, 0));
    wait_for(c, WAIT_MWDT + 1, mwdt_end(c, 1));
    wait_for(c, WAIT_RWDT, rwdt_end(c));
    bool fed = c->rtc[RTC_SWD_CONF] & (SWD_AUTO_FEED | SWD_DISABLE);
    wait_for(c, WAIT_SWD, fed ? NEVER : c->swd_fed + SWD_TIME);
}

static void watchdog_feed(chip *c, watchdog *w) {
    w->since = c->now;
    w->stage = 0;
    watchdogs_plan(c);
}

static void timg_irqs(chip *c, int n) {
    source(c, n ? SOURCE_TG1_WDT : SOURCE_TG0_WDT, c->timg[n][TG_INT_RAW] & c->timg[n][TG_INT_ENA]);
}

static void rtc_irqs(chip *c) {
    source(c, SOURCE_RTC, c->rtc[RTC_INT_RAW] & c->rtc[RTC_INT_ENA]);
}

static void mwdt_due(chip *c, int n) {
    uint32_t config = c->timg[n][TG_WDTCONFIG0], stage = c->mwdt[n].stage;
    uint32_t action = config & WDT_EN ? config >> (29 - 2 * stage) & 3 : stage ? STAGE_OFF : STAGE_CORE;
    c->mwdt[n].stage = (stage + 1) & 3;
    c->mwdt[n].since = c->now;
    if (action == STAGE_INTERRUPT)
        c->timg[n][TG_INT_RAW] |= TG_INT_WDT;
    if (action == STAGE_CPU)
        ask_reset(c, n ? RESET_MWDT1_CPU : RESET_MWDT0_CPU);
    if (action == STAGE_CORE)
        ask_reset(c, n ? RESET_MWDT1 : RESET_MWDT0);
    timg_irqs(c, n);
    watchdogs_plan(c);
}

static void rwdt_due(chip *c) {
    uint32_t config = c->rtc[RTC_WDTCONFIG0], stage = c->rwdt.stage;
    uint32_t action = config & WDT_EN ? config >> (28 - 3 * stage) & 7 : stage ? STAGE_OFF : STAGE_SYSTEM;
    c->rwdt.stage = (stage + 1) & 3;
    c->rwdt.since = c->now;
    if (action == STAGE_INTERRUPT)
        c->rtc[RTC_INT_RAW] |= RTC_INT_WDT;
    if (action == STAGE_CPU)
        ask_reset(c, RESET_RWDT_CPU);
    if (action == STAGE_CORE)
        ask_reset(c, RESET_RWDT_CORE);
    if (action == STAGE_SYSTEM)
        ask_reset(c, RESET_RWDT);
    rtc_irqs(c);
    watchdogs_plan(c);
}

/* TRM 11.2.5: how many periods of the crystal so many of the slow oscillator last. */
static void calibration_due(chip *c) {
    uint32_t *r = c->timg[0];
    uint64_t length = (uint64_t)(r[TG_RTCCALICFG] >> 16 & 0x7fff) * c->slow_tick;
    r[TG_RTCCALICFG] |= CALI_RDY;
    r[TG_RTCCALICFG1] = (uint32_t)(length / XTAL_PS) << 7 | 1;
}

static void calibration_wrote(nh_part *p, chip *c, int n, uint32_t old, uint32_t value) {
    uint32_t *config = &c->timg[n][TG_RTCCALICFG];
    if (n)
        refuse(p, "the calibration in timer group 1");
    *config = (value & ~CALI_RDY) | (old & value & CALI_START ? old & CALI_RDY : 0);
    if (n || !(value & CALI_START)) {
        wait_for(c, WAIT_CALIBRATION, NEVER);
    } else if (!(old & CALI_START)) {
        if (value & (CALI_CYCLING | 3 << 13))
            refuse(p, "a calibration that is repeated or of another clock than RC_SLOW_CLK");
        wait_for(c, WAIT_CALIBRATION, c->now + ticks_time(c->slow_tick, value >> 16 & 0x7fff));
    }
}

/* Whether the key lets a write through. */
static bool timg_open(const chip *c, int n, uint32_t at) {
    return at < TG_WDTCONFIG0 || at >= TG_WDTWPROTECT || c->timg[n][TG_WDTWPROTECT] == WDT_KEY;
}

static void timg_wrote(nh_part *p, chip *c, int n, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->timg[n];
    if (at == TG_WDTCONFIG0) {
        r[at] = value & ~TG_WDT_UPDATE;
        if (!(old & WDT_EN) && value & WDT_EN)
            watchdog_feed(c, &c->mwdt[n]);
    } else if (at == TG_WDTCONFIG1) {
        r[at] = value & ~1u;
    } else if (at == TG_WDTFEED) {
        watchdog_feed(c, &c->mwdt[n]);
    } else if (at == TG_RTCCALICFG) {
        calibration_wrote(p, c, n, old, value);
    } else if (at == TG_INT_CLR) {
        r[TG_INT_RAW] &= ~value;
    }
    timg_irqs(c, n);
    watchdogs_plan(c);
}

static void timg_reset(chip *c, int n) {
    c->mwdt[n] = (watchdog){.since = c->now};
    if (!n)
        wait_for(c, WAIT_CALIBRATION, NEVER);
    timg_irqs(c, n);
    watchdogs_plan(c);
}

/* ---------------------------------------------------------------- the RTC */

#define SW_SYS_RST BIT(31)
#define SW_CPU_RST BIT(5)
/* The low bits are about a reset of the whole chip, which bit 8 would allow, and about sleep. */
#define WDTCONFIG0_CAN (0x2ff | RTC_WDT_FLASHBOOT | 63 << 13 | 0xfff << 19 | 0x80000000)
/* Sleep and everything that belongs to it is left out. */
static const reg rtc_regs[] = {
    {RTC_OPTIONS0, 1, PLAIN, 0x1c00a000, SW_SYS_RST | SW_CPU_RST, "RTC_CNTL_OPTIONS0_REG"},
    {0x34 / 4, 1, PLAIN, 0xc40000, BIT(22), "RTC_CNTL_ANA_CONF_REG"}, /* power of the bus to the ADC */
    {RTC_RESET_STATE, 1, SHOWN, 0, 0, "RTC_CNTL_RESET_STATE_REG"},
    {RTC_INT_ENA, 1, PLAIN, 0, RTC_INT_WDT, "RTC_CNTL_INT_ENA_RTC_REG"},
    {RTC_INT_RAW, 1, PLAIN, 0, 0, "RTC_CNTL_INT_RAW_RTC_REG"},
    {RTC_INT_ST, 1, SHOWN, 0, 0, "RTC_CNTL_INT_ST_RTC_REG"},
    {RTC_INT_CLR, 1, ACTS, 0, ~0u, "RTC_CNTL_INT_CLR_RTC_REG"},
    {RTC_STORE, 4, PLAIN, 0, ~0u, "RTC_CNTL_STOREn_REG"},
    {RTC_WDTCONFIG0, 1, PLAIN, 0x13214, WDTCONFIG0_CAN, "RTC_CNTL_WDTCONFIG0_REG"},
    {RTC_WDTCONFIG1, 1, PLAIN, 200000, ~0u, "RTC_CNTL_WDTCONFIG1_REG"},
    {RTC_WDTCONFIG1 + 1, 1, PLAIN, 80000, ~0u, "RTC_CNTL_WDTCONFIG2_REG"},
    {RTC_WDTCONFIG1 + 2, 2, PLAIN, 0xfff, ~0u, "RTC_CNTL_WDTCONFIG3_REG"},
    {RTC_WDTFEED, 1, ACTS, 0, BIT(31), "RTC_CNTL_WDTFEED_REG"},
    {RTC_WDTWPROTECT, 1, PLAIN, 0, ~0u, "RTC_CNTL_WDTWPROTECT_REG"},
    {RTC_SWD_CONF, 1, PLAIN, 0x4b00000, 15u << 28, "RTC_CNTL_SWD_CONF_REG"},
    {RTC_SWD_WPROTECT, 1, PLAIN, 0, ~0u, "RTC_CNTL_SWD_WPROTECT_REG"},
    {RTC_STORE4, 4, PLAIN, 0, ~0u, "RTC_CNTL_STOREn_REG"},
};

static bool rtc_open(const chip *c, uint32_t at) {
    if (at >= RTC_WDTCONFIG0 && at <= RTC_WDTFEED)
        return c->rtc[RTC_WDTWPROTECT] == WDT_KEY;
    return at != RTC_SWD_CONF || c->rtc[RTC_SWD_WPROTECT] == SWD_KEY;
}

static uint32_t rtc_reads(const chip *c, uint32_t at) {
    if (at == RTC_RESET_STATE)
        return 0x3000 | c->cause;
    return c->rtc[RTC_INT_RAW] & c->rtc[RTC_INT_ENA];
}

static void rtc_wrote(chip *c, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->rtc;
    if (at == RTC_OPTIONS0) {
        r[at] = old;
        if (value & SW_SYS_RST)
            ask_reset(c, RESET_SOFTWARE);
        else if (value & SW_CPU_RST)
            ask_reset(c, RESET_SOFTWARE_CPU);
    } else if (at == RTC_WDTCONFIG0) {
        if (!(old & WDT_EN) && value & WDT_EN)
            watchdog_feed(c, &c->rwdt);
    } else if (at == RTC_WDTFEED) {
        watchdog_feed(c, &c->rwdt);
    } else if (at == RTC_SWD_CONF) {
        r[at] = value & ~(SWD_FEED | SWD_FLAG_CLR | (value & SWD_FLAG_CLR ? SWD_FLAG : 0));
        if (value & SWD_FEED || (old & ~value & SWD_AUTO_FEED))
            c->swd_fed = c->now;
    } else if (at == RTC_INT_CLR) {
        r[RTC_INT_RAW] &= ~value;
    }
    rtc_irqs(c);
    watchdogs_plan(c);
}
