/* time.c - system timer (TRM chapter 10), general timers (chapter 11), watchdogs (chapter 12) and the measurement of
 * the slow oscillator (11.2.5). */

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
    if (c->systimer.r[ST_CONF] & TARGET_ON(n) && unit_counts(c, unit) && !c->systimer.stuck[n]) {
        /* TRM table 10.4-2: one that has gone by raises its alarm at once. */
        uint64_t target = c->systimer.target[n], count = c->systimer.count[unit];
        when = target <= count || c->systimer.missed[n] ? c->now
                                                        : c->systimer.since[unit] + (target - count) * SYSTIMER_PS;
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

/* A comparator that is off, or whose settings are loaded anew, does not forget the end of a period: it reports it as
 * soon as it is on. Measured on a real chip, as all of the following (examples/truth/handover). */
static void systimer_remembers(chip *c, int n) {
    int unit = unit_of_target(c, n);
    if (c->systimer.r[ST_TARGET_CONF + n] & PERIOD_MODE && !(c->systimer.r[ST_CONF] & TARGET_ON(n)) &&
        unit_counts(c, unit) && unit_count(c, unit) >= c->systimer.target[n])
        c->systimer.missed[n] = true;
}

static void systimer_due(nh_part *p, chip *c, int n) {
    c->systimer.r[ST_RAW] |= BIT(n);
    if (c->systimer.missed[n]) {
        c->systimer.missed[n] = false;
        systimer_plan(c, n);
    } else if (c->systimer.r[ST_TARGET_CONF + n] & PERIOD_MODE) {
        c->systimer.target[n] += c->systimer.length[n];
        /* It reports when the count arrives at the next end. Where that has gone by already, it never arrives, and no
         * new length helps before the comparator has been off. */
        if (c->systimer.target[n] <= unit_count(c, unit_of_target(c, n)) + 1) {
            c->systimer.stuck[n] = true;
            nh_fault(
                p,
                "target %d of the system timer reports this once and then no more: its next period, %u long, is over "
                "already. Load the length (SYSTIMER_COMPn_LOAD) before SYSTIMER_TARGETn_WORK_EN",
                n, (unsigned)c->systimer.length[n]);
        }
        systimer_plan(c, n);
    }
    systimer_irqs(c);
}

/* TRM 10.5.3: where the periods begin, with the mode, and with a new length while the target is off. One of 0 is over
 * after one count. */
static void periods_begin(chip *c, int n) {
    uint32_t length = c->systimer.length[n];
    c->systimer.target[n] = unit_count(c, unit_of_target(c, n)) + (length ? length : 1);
}

/* TRM 10.5.2 and 10.5.3: the settings of a target come into force with this. */
static void target_load(chip *c, int n) {
    bool on = c->systimer.r[ST_CONF] & TARGET_ON(n);
    systimer_remembers(c, n);
    uint32_t conf = c->systimer.r[ST_TARGET_CONF + n], *target = &c->systimer.r[ST_TARGET_HI + 2 * n];
    c->systimer.length[n] = conf & 0x3ffffff;
    if (conf & PERIOD_MODE) {
        /* One that is on lets the period end that it has begun: the new length is that of the next one. */
        if (!on)
            periods_begin(c, n);
    } else {
        c->systimer.target[n] = ((uint64_t)target[0] << 32 | target[1]) & COUNT_MASK;
    }
}

static void unit_set(chip *c, int unit, uint64_t count) {
    c->systimer.count[unit] = count;
    c->systimer.since[unit] = c->now;
}

static void systimer_wrote(chip *c, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->systimer.r;
    if (at == ST_CONF) {
        for (int unit = 0; unit < 2; unit++) {
            if (!((old ^ value) & UNIT_ON(unit)))
                continue;
            r[at] = old;
            unit_set(c, unit, unit_count(c, unit));
            r[at] = value;
        }
        for (int n = 0; n < 3; n++)
            if (!(value & TARGET_ON(n)))
                c->systimer.stuck[n] = false;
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
        int n = (int)(at - ST_TARGET_CONF);
        if (~old & value & PERIOD_MODE)
            periods_begin(c, n);
        if (!(value & PERIOD_MODE))
            c->systimer.missed[n] = false;
    } else if (at - ST_COMP_LOAD < 3) {
        target_load(c, (int)(at - ST_COMP_LOAD));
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
    memset(c->systimer.missed, 0, sizeof c->systimer.missed);
    memset(c->systimer.stuck, 0, sizeof c->systimer.stuck);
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
    TG_RTCCALICFG2,
    TG_REGCLK = 0xfc / 4,
    TG_T0CONFIG = 0,
    TG_T0LO,
    TG_T0HI,
    TG_T0UPDATE,
    TG_T0ALARMLO,
    TG_T0ALARMHI,
    TG_T0LOADLO,
    TG_T0LOADHI,
    TG_T0LOAD,
};
#define T0_USE_XTAL BIT(9)
#define T0_ALARM_EN BIT(10)
#define T0_DIVIDER_RST BIT(12)
#define T0_DIVIDER(config) ((config) >> 13 & 0xffff)
#define T0_AUTORELOAD BIT(29)
#define T0_INCREASE BIT(30)
#define T0_EN BIT(31)
#define T0_CONFIG_CAN (T0_USE_XTAL | T0_ALARM_EN | T0_DIVIDER_RST | 0xffffu << 13 | T0_AUTORELOAD | T0_INCREASE | T0_EN)
#define T0_HIGH_BITS 0x3fffffu
#define T0_MASK (BIT64(54) - 1)
#define TIMER_CLK_IS_ACTIVE BIT(30)
#define WDT_KEY 0x50d83aa1u
#define TG_WDT_FLASHBOOT BIT(14)
#define TG_WDT_USE_XTAL BIT(21)
#define TG_WDT_UPDATE BIT(22)
#define WDT_EN BIT(31)
#define TG_INT_T0 BIT(0)
#define TG_INT_WDT BIT(1)
#define CALI_CYCLING BIT(12)
#define CALI_RDY BIT(15)
#define CALI_START BIT(31)
#define CALI_TIMEOUT BIT(0) /* in the last of its three registers */

#define TG_WDTCONFIG0_CAN (TG_WDT_FLASHBOOT | 63 << 15 | TG_WDT_USE_XTAL | TG_WDT_UPDATE | 0xff800000)
static const reg timg_regs[] = {
    {TG_T0CONFIG, 1, PLAIN, 0x60002000, T0_CONFIG_CAN, "TIMG_T0CONFIG_REG"},
    {TG_T0LO, 2, PLAIN, 0, 0, "TIMG_T0LO_REG and TIMG_T0HI_REG"},
    /* It says that the count has been copied, which takes no time here. */
    {TG_T0UPDATE, 1, ACTS, 0, ~0u, "TIMG_T0UPDATE_REG"},
    {TG_T0ALARMLO, 1, PLAIN, 0, ~0u, "TIMG_T0ALARMLO_REG"},
    {TG_T0ALARMHI, 1, PLAIN, 0, T0_HIGH_BITS, "TIMG_T0ALARMHI_REG"},
    {TG_T0LOADLO, 1, PLAIN, 0, ~0u, "TIMG_T0LOADLO_REG"},
    {TG_T0LOADHI, 1, PLAIN, 0, T0_HIGH_BITS, "TIMG_T0LOADHI_REG"},
    {TG_T0LOAD, 1, ACTS, 0, ~0u, "TIMG_T0LOAD_REG"},
    {TG_WDTCONFIG0, 1, PLAIN, 0x4c000, TG_WDTCONFIG0_CAN, "TIMG_WDTCONFIG0_REG"},
    {TG_WDTCONFIG1, 1, PLAIN, 0x10000, 0xffff0001, "TIMG_WDTCONFIG1_REG"},
    {TG_WDTCONFIG2, 1, PLAIN, 26000000, ~0u, "TIMG_WDTCONFIG2_REG"},
    {TG_WDTCONFIG2 + 1, 1, PLAIN, 0x7ffffff, ~0u, "TIMG_WDTCONFIG3_REG"},
    {TG_WDTCONFIG2 + 2, 2, PLAIN, 0xfffff, ~0u, "TIMG_WDTCONFIG4_REG"},
    {TG_WDTFEED, 1, ACTS, 0, ~0u, "TIMG_WDTFEED_REG"},
    {TG_WDTWPROTECT, 1, PLAIN, WDT_KEY, ~0u, "TIMG_WDTWPROTECT_REG"},
    {TG_RTCCALICFG, 1, SHOWN, 0x13000, 0xfffff000, "TIMG_RTCCALICFG_REG"},
    {TG_RTCCALICFG1, 1, SHOWN, 0, 0, "TIMG_RTCCALICFG1_REG"},
    {TG_INT_ENA, 1, PLAIN, 0, TG_INT_T0 | TG_INT_WDT, "TIMG_INT_ENA_TIMERS_REG"},
    {TG_INT_RAW, 1, PLAIN, 0, 0, "TIMG_INT_RAW_TIMERS_REG"},
    {TG_INT_ST, 1, SHOWN, 0, 0, "TIMG_INT_ST_TIMERS_REG"},
    {TG_INT_CLR, 1, ACTS, 0, ~0u, "TIMG_INT_CLR_TIMERS_REG"},
    {TG_RTCCALICFG2, 1, SHOWN, 0xffffff98, 0xfffffff9, "TIMG_RTCCALICFG2_REG"},
    {TG_REGCLK, 1, PLAIN, 0x60000000, BIT(31) | BIT(30), "TIMG_REGCLK_REG"},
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
    RTC_SLP_TIMER0,
    RTC_SLP_TIMER1,
    RTC_TIME_UPDATE,
    RTC_TIME_LOW0,
    RTC_TIME_HIGH0,
    RTC_STATE0,
    RTC_TIMER1,
    RTC_TIMER3 = 0x24 / 4,
    RTC_TIMER4,
    RTC_TIMER5,
    RTC_TIMER6,
    RTC_ANA_CONF = 0x34 / 4,
    RTC_RESET_STATE,
    RTC_WAKEUP_STATE,
    RTC_INT_ENA = 0x40 / 4,
    RTC_INT_RAW,
    RTC_INT_ST,
    RTC_INT_CLR,
    RTC_STORE = 0x50 / 4,
    RTC_REJECT_CONF = 0x68 / 4,
    RTC_CLK_CONF = 0x70 / 4,
    RTC_SLOW_CLK_CONF,
    RTC_SDIO_CONF = 0x78 / 4,
    RTC_BIAS_CONF,
    RTC_REGULATOR,
    RTC_DIG_PWC = 0x88 / 4,
    RTC_DIG_ISO,
    RTC_WDTCONFIG0,
    RTC_WDTCONFIG1,
    RTC_WDTFEED = 0xa4 / 4,
    RTC_WDTWPROTECT,
    RTC_SWD_CONF,
    RTC_SWD_WPROTECT,
    RTC_STORE4 = 0xb8 / 4,
    RTC_DIG_PAD_HOLD = 0xd4 / 4,
    RTC_REJECT_CAUSE = 0xf0 / 4,
    RTC_WAKEUP_CAUSE = 0xf8 / 4,
    RTC_BROWN_OUT = 0xd8 / 4,
    RTC_FIB_SEL = 0x10c / 4,
    RTC_GPIO_WAKEUP = 0x110 / 4,
    RTC_SENSOR_CTRL = 0x11c / 4,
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
    for (int n = 0; n < 2 && !c->dozes; n++) /* their clock stands still in a sleep */
        wait_for(c, WAIT_MWDT + n, mwdt_end(c, n));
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
    uint32_t on = c->timg[n][TG_INT_RAW] & c->timg[n][TG_INT_ENA];
    source(c, n ? SOURCE_TG1_T0 : SOURCE_TG0_T0, on & TG_INT_T0);
    source(c, n ? SOURCE_TG1_WDT : SOURCE_TG0_WDT, on & TG_INT_WDT);
}

/* -------------------------------------------------------- general timers */

/* What a count of the timer lasts as its registers stand, or 0 while it stands. TRM 11.2.1: a divider of 1 is 2. */
static nh_time general_tick(const chip *c, int n) {
    uint32_t config = c->timg[n][TG_T0CONFIG], divider = T0_DIVIDER(config);
    if (!(config & T0_EN) || !(c->timg[n][TG_REGCLK] & TIMER_CLK_IS_ACTIVE))
        return 0;
    return (config & T0_USE_XTAL ? XTAL_PS : apb_period(c)) * (!divider ? 0x10000 : divider == 1 ? 2 : divider);
}

/* Its count is that of now. `up`: the way it went until now. */
static void general_counts(chip *c, int n, bool up) {
    timer *t = &c->timers[n];
    if (!t->tick)
        return;
    uint64_t counts = (c->now - t->since) / t->tick;
    t->count = (up ? t->count + counts : t->count - counts) & T0_MASK;
    t->since += counts * t->tick;
}

static bool general_up(const chip *c, int n) {
    return c->timg[n][TG_T0CONFIG] & T0_INCREASE;
}

/* After general_counts(): when the alarm comes. TRM tables 11.2-1 and 11.2-2: one that has gone by, by less than half
 * of the range, comes at once. One of a timer that stands waits until it counts, which the manual does not say. */
static void general_plan(chip *c, int n) {
    const uint32_t *r = c->timg[n];
    const timer *t = &c->timers[n];
    nh_time when = NEVER;
    if (t->tick && r[TG_T0CONFIG] & T0_ALARM_EN) {
        uint64_t alarm = (uint64_t)r[TG_T0ALARMHI] << 32 | r[TG_T0ALARMLO];
        uint64_t left = (general_up(c, n) ? alarm - t->count : t->count - alarm) & T0_MASK;
        when = !left || left > BIT64(53) ? c->now : t->since + ticks_time(t->tick, left);
    }
    wait_for(c, WAIT_TIMER + n, when);
}

/* The clock may be another now, or may have been switched. The divider keeps what it has counted while the timer
 * stands. */
static void general_clocks(chip *c, int n) {
    timer *t = &c->timers[n];
    nh_time tick = general_tick(c, n);
    general_counts(c, n, general_up(c, n));
    if (tick != t->tick) {
        nh_time into = t->tick ? c->now - t->since : t->into;
        t->into = into;
        t->since = c->now - (tick && into >= tick ? tick - 1 : into);
        t->tick = tick;
    }
    if (!c->dozes)
        general_plan(c, n);
}

static void general_set(chip *c, int n) {
    const uint32_t *r = c->timg[n];
    c->timers[n].count = (uint64_t)r[TG_T0LOADHI] << 32 | r[TG_T0LOADLO];
}

static void general_due(chip *c, int n) {
    uint32_t *r = c->timg[n];
    general_counts(c, n, general_up(c, n));
    r[TG_INT_RAW] |= TG_INT_T0;
    r[TG_T0CONFIG] &= ~T0_ALARM_EN;
    if (r[TG_T0CONFIG] & T0_AUTORELOAD)
        general_set(c, n);
    timg_irqs(c, n);
}

static void general_wrote(nh_part *p, chip *c, int n, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->timg[n];
    timer *t = &c->timers[n];
    general_counts(c, n, at == TG_T0CONFIG ? old & T0_INCREASE : general_up(c, n));
    if (at == TG_T0CONFIG) {
        if (old & value & T0_EN && (T0_DIVIDER(old ^ value) || value & T0_DIVIDER_RST))
            nh_fault(
                p,
                "the divider of the timer in group %d is changed or reset while the timer counts, and what comes of "
                "that nobody can tell (TRM 11.2.1): clear TIMG_T0_EN first",
                n);
        r[at] = value & ~T0_DIVIDER_RST;
        if (value & T0_DIVIDER_RST)
            t->since = c->now, t->into = 0;
    } else if (at == TG_T0UPDATE) {
        r[TG_T0LO] = (uint32_t)t->count;
        r[TG_T0HI] = (uint32_t)(t->count >> 32);
    } else if (at == TG_T0LOAD) {
        general_set(c, n);
    }
    general_clocks(c, n);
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

/* TRM 11.2.5: how many periods of the crystal so many of a slower clock last. How the bits of the registers behave
 * was measured on a real chip (examples/truth/handover). */

/* 17.5 MHz by default, TRM 6.2.3; that chip had 20.4. */
#define FAST_BY_256 (256 * NH_S / 17500000)
/* Of the ready bit of measurements that repeat themselves: an estimate. A loop of 63 cycles saw every third or so. */
#define CALI_PULSE (NH_US / 4)

/* A period of the clock that is measured, or 0: nobody connects a crystal of 32 kHz here. */
static nh_time calibrated_tick(const chip *c) {
    uint32_t select = c->timg[0][TG_RTCCALICFG] >> 13 & 3;
    return select == 1 ? FAST_BY_256 : select == 2 ? 0 : c->slow_tick;
}
static nh_time calibration_length(const chip *c) {
    nh_time tick = calibrated_tick(c);
    return tick ? ticks_time(tick, c->timg[0][TG_RTCCALICFG] >> 16 & 0x7fff) : NEVER;
}
static nh_time calibration_limit(const chip *c) {
    return (nh_time)(c->timg[0][TG_RTCCALICFG2] >> 7) * XTAL_PS;
}
/* From a reset on it measures again and again, until a program asks for one measurement. */
static bool calibration_repeats(uint32_t config) {
    return config & CALI_CYCLING && !(config & CALI_START);
}
static uint32_t calibration_result(const chip *c) {
    nh_time length = calibration_length(c);
    return length == NEVER ? 0 : (uint32_t)(length / XTAL_PS) << 7;
}

static uint32_t timg_reads(const chip *c, int n, uint32_t at) {
    const uint32_t *r = c->timg[n];
    if (at == TG_INT_ST)
        return r[TG_INT_RAW] & r[TG_INT_ENA];
    if (n || !calibration_repeats(r[TG_RTCCALICFG]))
        return r[at];
    nh_time length = calibration_length(c), limit = calibration_limit(c), runs = c->now - c->calibrates_since;
    if (at == TG_RTCCALICFG1)
        return length == NEVER ? r[at] : calibration_result(c) | 1;
    if (at == TG_RTCCALICFG2)
        return r[at] | (limit < length && runs >= limit ? CALI_TIMEOUT : 0);
    /* With one period each, a real chip needs two for a measurement. */
    nh_time turn = length == NEVER || limit < length ? 0 : length + calibrated_tick(c);
    return r[at] | (turn && runs >= turn && runs % turn < CALI_PULSE ? CALI_RDY : 0);
}

static void calibration_plan(chip *c) {
    uint32_t config = c->timg[0][TG_RTCCALICFG];
    nh_time length = calibration_length(c), limit = calibration_limit(c);
    bool runs = config & CALI_START && !(config & CALI_RDY) && !(c->timg[0][TG_RTCCALICFG2] & CALI_TIMEOUT);
    nh_time end = c->calibrates_since + (length < limit ? length : limit);
    wait_for(c, WAIT_CALIBRATION, !runs ? NEVER : end < c->now ? c->now : end);
}

static void calibration_due(chip *c) {
    uint32_t *r = c->timg[0];
    if (calibration_limit(c) < calibration_length(c)) {
        r[TG_RTCCALICFG2] |= CALI_TIMEOUT;
        return;
    }
    r[TG_RTCCALICFG] |= CALI_RDY;
    r[TG_RTCCALICFG1] = calibration_result(c);
}

static void calibration_wrote(nh_part *p, chip *c, int n, uint32_t at, uint32_t value) {
    uint32_t *r = c->timg[n], old = r[at];
    if (n)
        refuse(p, "the calibration in timer group 1");
    if (at == TG_RTCCALICFG2) {
        r[at] = (value & ~CALI_TIMEOUT) | (old & CALI_TIMEOUT);
        if (calibration_repeats(r[TG_RTCCALICFG]))
            c->calibrates_since = c->now;
    } else {
        bool begins = value & ~old & CALI_START;
        if (!n && calibration_repeats(old) && !calibration_repeats(value)) {
            r[at] = old;
            r[TG_RTCCALICFG1] = calibration_result(c);
        }
        r[at] = (value & ~CALI_RDY) | (begins || calibration_repeats(value) ? 0 : old & CALI_RDY);
        if (begins)
            r[TG_RTCCALICFG2] &= ~CALI_TIMEOUT;
        if (begins || calibration_repeats(value))
            c->calibrates_since = c->now;
    }
    if (!n)
        calibration_plan(c);
}

/* Whether the key lets a write through. */
static bool timg_open(const chip *c, int n, uint32_t at) {
    return at < TG_WDTCONFIG0 || at >= TG_WDTWPROTECT || c->timg[n][TG_WDTWPROTECT] == WDT_KEY;
}

static void timg_wrote(nh_part *p, chip *c, int n, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->timg[n];
    if (at <= TG_T0LOAD) {
        general_wrote(p, c, n, at, old, value);
        return;
    }
    if (at == TG_REGCLK) {
        general_clocks(c, n);
    } else if (at == TG_WDTCONFIG0) {
        r[at] = value & ~TG_WDT_UPDATE;
        if (!(old & (WDT_EN | TG_WDT_FLASHBOOT)) || (value & ~old & WDT_EN))
            watchdog_feed(c, &c->mwdt[n]);
    } else if (at == TG_WDTCONFIG1) {
        r[at] = value & ~1u;
    } else if (at == TG_WDTFEED) {
        watchdog_feed(c, &c->mwdt[n]);
    } else if (at == TG_RTCCALICFG || at == TG_RTCCALICFG2) {
        calibration_wrote(p, c, n, at, value);
    } else if (at == TG_INT_CLR) {
        r[TG_INT_RAW] &= ~value;
    }
    timg_irqs(c, n);
    watchdogs_plan(c);
}

static void timg_reset(chip *c, int n) {
    c->mwdt[n] = (watchdog){.since = c->now};
    c->timers[n] = (timer){.since = c->now};
    general_plan(c, n);
    if (!n) {
        wait_for(c, WAIT_CALIBRATION, NEVER);
        c->calibrates_since = c->now;
    }
    timg_irqs(c, n);
    watchdogs_plan(c);
}

/* ---------------------------------------------------------------- the RTC */

#define SW_SYS_RST BIT(31)
#define SW_CPU_RST BIT(5)
/* The low bits are about a reset of the whole chip, which bit 8 would allow, and about sleep. */
#define WDTCONFIG0_CAN (0x2ff | RTC_WDT_FLASHBOOT | BIT(11) | 63 << 13 | 0xfff << 19 | 0x80000000)
/* What the manual does not name of them is as in ESP-IDF, rtc_cntl_reg.h. */
static const reg rtc_regs[] = {
    {RTC_OPTIONS0, 1, PLAIN, 0x1c00a000, SW_SYS_RST | SW_CPU_RST | BIT(13) | 0x540, "RTC_CNTL_OPTIONS0_REG"},
    {RTC_SLP_TIMER0, 1, PLAIN, 0, ~0u, "RTC_CNTL_SLP_TIMER0_REG"},
    {RTC_SLP_TIMER1, 1, PLAIN, 0, 0x1ffff, "RTC_CNTL_SLP_TIMER1_REG"},
    {RTC_TIME_UPDATE, 1, ACTS, 0, BIT(31), "RTC_CNTL_TIME_UPDATE_REG"},
    {RTC_TIME_LOW0, 2, PLAIN, 0, 0, "RTC_CNTL_TIME_LOW0_REG"},
    {RTC_STATE0, 1, PLAIN, 0, BIT(31), "RTC_CNTL_STATE0_REG"},
    {RTC_TIMER1, 1, PLAIN, 0x28140403, 0xffffffc0, "RTC_CNTL_TIMER1_REG"},
    /* How long the parts of the chip take that a sleep may switch off. In the only sleep that is modelled they stay on,
     * but for the radio. */
    {RTC_TIMER3, 1, PLAIN, 0x0a080a08, ~0u, "RTC_CNTL_TIMER3_REG"},
    {RTC_TIMER4, 1, PLAIN, 0x10200a08, ~0u, "RTC_CNTL_TIMER4_REG"},
    {RTC_TIMER6, 1, PLAIN, 0x0a080000, 0xffff0000, "RTC_CNTL_TIMER6_REG"},
    {RTC_TIMER5, 1, PLAIN, 0x8000, 0xff00, "RTC_CNTL_TIMER5_REG"},
    {RTC_ANA_CONF, 1, PLAIN, 0xc40000, BIT(22) | BIT(20) | BIT(18),
     "RTC_CNTL_ANA_CONF_REG"}, /* 22: the bus to the ADC */
    /* A supply that is too low and a clock that stumbles: ESP-IDF chooses who resets the chip then, at 2.51 V.
     * Below 2.7 V this one is off already, and its clock never stumbles. */
    {RTC_BROWN_OUT, 1, PLAIN, 0x43ff0010, 0x7ffffff0, "RTC_CNTL_BROWN_OUT_REG"},
    {RTC_FIB_SEL, 1, PLAIN, 7, 7, "RTC_CNTL_FIB_SEL_REG"},
    {RTC_WAKEUP_STATE, 1, PLAIN, 12u << 15, 12u << 15, "RTC_CNTL_WAKEUP_STATE_REG"},
    {RTC_REJECT_CONF, 1, PLAIN, 0, BIT(30) | 12u << 12, "RTC_CNTL_SLP_REJECT_CONF_REG"},
    /* Bits 3 to 10, 12 to 14, 17 to 24 and 29 are about the fast oscillator inside and about the clock of the RTC:
     * nothing that is modelled runs from these. */
    {RTC_CLK_CONF, 1, PLAIN, 0x11583218, BIT(29) | BIT(28) | BIT(26) | 0x1ff << 16 | 7 << 12 | BIT(10) | 0x1f << 3,
     "RTC_CNTL_CLK_CONF_REG"},
    {RTC_SLOW_CLK_CONF, 1, PLAIN, BIT(22), BIT(22), "RTC_CNTL_SLOW_CLK_CONF_REG"}, /* a divider stays 0 */
    {RTC_SDIO_CONF, 1, PLAIN, 0x0ab0be0a, BIT(22) | BIT(21), "RTC_CNTL_SDIO_CONF_REG"},
    {RTC_BIAS_CONF, 1, PLAIN, 0x10800, 0x3ffc1ff, "RTC_CNTL_BIAS_CONF_REG"},
    /* Bits 14 to 21 tune the slow oscillator inside. ESP-IDF and esp-hal set all of them, and what they then expect is
     * the 136 kHz that it always has here. */
    {RTC_REGULATOR, 1, PLAIN, 0xa0000000, 0xf03fc000, "RTC_CNTL_REG"},
    /* What is set after a reset forces supplies on and isolations off. The awake chip has them so anyway, and programs
     * of ESP-IDF and esp-hal take the force away at their start. */
    {RTC_DIG_PWC, 1, PLAIN, 0x555010, 0xf8000000 | 0x555010 | BIT(17) | BIT(11), "RTC_CNTL_DIG_PWC_REG"},
    {RTC_DIG_ISO, 1, PLAIN, 0xaa805080, 0xaa805080 | BIT(28) | BIT(22), "RTC_CNTL_DIG_ISO_REG"},
    {RTC_DIG_PAD_HOLD, 1, PLAIN, 0, 0, "RTC_CNTL_DIG_PAD_HOLD_REG"},
    {RTC_SENSOR_CTRL, 1, PLAIN, 0, 3u << 30, "RTC_CNTL_SENSOR_CTRL_REG"}, /* the supply of the ADC */
    {RTC_GPIO_WAKEUP, 1, PLAIN, 0, 0, "RTC_CNTL_GPIO_WAKEUP_REG"},
    {RTC_REJECT_CAUSE, 1, PLAIN, 0, 0, "RTC_CNTL_SLP_REJECT_CAUSE_REG"},
    {RTC_WAKEUP_CAUSE, 1, PLAIN, 0, 0, "RTC_CNTL_SLP_WAKEUP_CAUSE_REG"},
    {RTC_RESET_STATE, 1, SHOWN, 0, 0, "RTC_CNTL_RESET_STATE_REG"},
    /* 9: that the supply is low, which never comes, see RTC_BROWN_OUT */
    {RTC_INT_ENA, 1, PLAIN, 0, RTC_INT_WDT | BIT(9), "RTC_CNTL_INT_ENA_RTC_REG"},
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

#define SLEEP_EN BIT(31)
#define RTC_INT_WAKEUP BIT(0)
#define RTC_INT_REJECT BIT(1)
#define RTC_INT_TIMER BIT(10)
#define TIMER_ALARM_EN BIT(16)
#define LIGHT_REJECT_EN BIT(30)
#define XTL_FORCE_PU BIT(13)
#define PLL_FORCE_PD (BIT(10) | BIT(8) | BIT(6))

/* Runs since the supply came, whatever is reset. */
static uint64_t rtc_count(const chip *c) {
    return c->rtc_counted + (c->now - c->rtc_since) / c->slow_tick;
}

/* The oscillator changes its speed. */
static void rtc_clock(chip *c, nh_time tick) {
    c->rtc_counted = rtc_count(c);
    c->rtc_since = c->now;
    c->slow_tick = tick;
}

static void rtc_alarm_plan(chip *c) {
    uint32_t high = c->rtc[RTC_SLP_TIMER1];
    uint64_t target = (uint64_t)(high & 0xffff) << 32 | c->rtc[RTC_SLP_TIMER0];
    bool on = high & TIMER_ALARM_EN && target > rtc_count(c);
    wait_for(c, WAIT_RTC_TIMER, on ? c->rtc_since + ticks_time(c->slow_tick, target - c->rtc_counted) : NEVER);
}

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

static void rtc_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->rtc;
    if (at == RTC_OPTIONS0) {
        r[at] = value & ~(SW_SYS_RST | SW_CPU_RST);
        if (value & 0x540)
            c->pll_set = false;
        if (value & SW_SYS_RST)
            ask_reset(c, RESET_SOFTWARE);
        else if (value & SW_CPU_RST)
            ask_reset(c, RESET_SOFTWARE_CPU);
    } else if (at == RTC_WDTCONFIG0) {
        if (!(old & (WDT_EN | RTC_WDT_FLASHBOOT)) || (value & ~old & WDT_EN)) /* it begins to run */
            watchdog_feed(c, &c->rwdt);
    } else if (at == RTC_WDTFEED) {
        watchdog_feed(c, &c->rwdt);
    } else if (at == RTC_SWD_CONF) {
        r[at] = value & ~(SWD_FEED | SWD_FLAG_CLR | (value & SWD_FLAG_CLR ? SWD_FLAG : 0));
        if (value & SWD_FEED || (old & ~value & SWD_AUTO_FEED))
            c->swd_fed = c->now;
    } else if (at == RTC_INT_CLR) {
        r[RTC_INT_RAW] &= ~value;
    } else if (at == RTC_SLP_TIMER0 || at == RTC_SLP_TIMER1) {
        rtc_alarm_plan(c);
        if (at == RTC_SLP_TIMER1 && value & ~old & TIMER_ALARM_EN && c->due[WAIT_RTC_TIMER] == NEVER)
            nh_fault(p,
                     "the alarm of the RTC timer is set to a time that has gone by; no document says what comes then");
    } else if (at == RTC_TIME_UPDATE) {
        r[RTC_TIME_LOW0] = (uint32_t)rtc_count(c);
        r[RTC_TIME_HIGH0] = (uint32_t)(rtc_count(c) >> 32);
    } else if (at == RTC_STATE0 && value & ~old & SLEEP_EN) {
        c->dozing = true;
        wait_for(c, WAIT_CORE, c->now);
    }
    rtc_irqs(c);
    watchdogs_plan(c);
}
