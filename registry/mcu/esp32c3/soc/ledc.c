/* ledc.c - the six outputs with pulses of variable width (TRM chapter 32), without fading.
 *
 * A timer has an alarm for the end of its period, a channel one for the next change of its level. */

/* Offsets / 4 */
enum {
    LEDC_CONF0,
    LEDC_HPOINT,
    LEDC_DUTY,
    LEDC_CONF1,
    LEDC_DUTY_R,
    LEDC_CHANNEL, /* words of one, all in a row */
    LEDC_TIMER = 0xa0 / 4,
    LEDC_RAW = 0xc0 / 4,
    LEDC_ST,
    LEDC_ENA,
    LEDC_CLR,
    LEDC_CONF,
};
/* LEDC_CHn_CONF0 */
#define LEDC_OUT_EN BIT(2)
#define LEDC_IDLE_HIGH BIT(3)
#define LEDC_CH_UP BIT(4)
/* LEDC_CHn_CONF1 */
#define LEDC_DUTY_START BIT(31)
#define LEDC_SCALE 0x3ffu
/* LEDC_TIMERx_CONF */
#define LEDC_PAUSE BIT(22)
#define LEDC_RST BIT(23)
#define LEDC_TIMER_UP BIT(25)

/* clang-format off */
#define LEDC_CH(n) \
    {LEDC_CHANNEL * (n) + LEDC_CONF0, 1, PLAIN, 0, 0x1f, "LEDC_CHn_CONF0_REG"}, \
    {LEDC_CHANNEL * (n) + LEDC_HPOINT, 1, PLAIN, 0, 0x3fff, "LEDC_CHn_HPOINT_REG"}, \
    {LEDC_CHANNEL * (n) + LEDC_DUTY, 1, PLAIN, 0, 0x7ffff, "LEDC_CHn_DUTY_REG"}, \
    {LEDC_CHANNEL * (n) + LEDC_CONF1, 1, PLAIN, BIT(30), ~0u, "LEDC_CHn_CONF1_REG"}, \
    {LEDC_CHANNEL * (n) + LEDC_DUTY_R, 1, PLAIN, 0, 0, "LEDC_CHn_DUTY_R_REG"}
#define LEDC_TIMER_CAN (0x3fffff | LEDC_PAUSE | LEDC_RST | LEDC_TIMER_UP)
#define LEDC_TIMER_REGS(n) \
    {LEDC_TIMER + 2 * (n), 1, PLAIN, LEDC_RST, LEDC_TIMER_CAN, "LEDC_TIMERx_CONF_REG"}, \
    {LEDC_TIMER + 2 * (n) + 1, 1, SHOWN, 0, 0, "LEDC_TIMERx_VALUE_REG"}
/* clang-format on */
static const reg ledc_regs[] = {
    LEDC_CH(0),
    LEDC_CH(1),
    LEDC_CH(2),
    LEDC_CH(3),
    LEDC_CH(4),
    LEDC_CH(5),
    LEDC_TIMER_REGS(0),
    LEDC_TIMER_REGS(1),
    LEDC_TIMER_REGS(2),
    LEDC_TIMER_REGS(3),
    {LEDC_RAW, 1, PLAIN, 0, 0, "LEDC_INT_RAW_REG"},
    {LEDC_ST, 1, SHOWN, 0, 0, "LEDC_INT_ST_REG"},
    {LEDC_ENA, 1, PLAIN, 0, 15, "LEDC_INT_ENA_REG"},
    {LEDC_CLR, 1, ACTS, 0, ~0u, "LEDC_INT_CLR_REG"},
    {LEDC_CONF, 1, PLAIN, 0, 3 | BIT(31), "LEDC_CONF_REG"},
};

/* Of the clock that all timers share; 0 while there is none. */
static nh_time ledc_tick(const chip *c) {
    uint32_t from = c->ledc.r[LEDC_CONF] & 3;
    return from == 1 ? apb_period(c) : from == 3 ? XTAL_PS : 0;
}

/* TRM 32.3.2.2: of 256 counts B last a tick longer than A, evenly spread. */
static nh_time counts_time(const chip *c, const ledc_timer *t, uint64_t counts) {
    return (counts * (t->divider >> 8) + (counts * (t->divider & 0xff) >> 8)) * ledc_tick(c);
}

static uint32_t timer_counts(const ledc_timer *t) {
    return BIT(t->bits);
}

static void ledc_level(nh_part *p, chip *c, int n, bool high) {
    if (high == c->ledc.high[n])
        return;
    c->ledc.high[n] = high;
    signal_changed(p, c, SIGNAL_LEDC + n);
}

static output ledc_output(const chip *c, int n) {
    return (output){true, true, c->ledc.high[n]};
}

static void ledc_irqs(chip *c) {
    source(c, SOURCE_LEDC, c->ledc.r[LEDC_RAW] & c->ledc.r[LEDC_ENA]);
}

/* The level from now to the next change within this period */
static void channel_plan(nh_part *p, chip *c, int n) {
    const ledc_channel *ch = &c->ledc.channels[n];
    const ledc_timer *t = &c->ledc.timers[ch->conf & 3];
    nh_time next = NEVER;
    if (!(ch->conf & LEDC_OUT_EN)) {
        ledc_level(p, c, n, c->ledc.r[LEDC_CHANNEL * n + LEDC_CONF0] & LEDC_IDLE_HIGH);
    } else if (t->runs) {
        nh_time rise = t->since + counts_time(c, t, t->first + ch->up);
        nh_time fall = t->since + counts_time(c, t, t->first + ch->up + ch->width);
        ledc_level(p, c, n, ch->width && c->now >= rise && c->now < fall);
        next = !ch->width ? NEVER : c->now < rise ? rise : c->now < fall ? fall : NEVER;
        if (next >= t->end) /* the next period has its own alarms */
            next = NEVER;
    }
    wait_for(c, WAIT_LEDC_CHANNEL + n, next);
}

/* TRM 32.3.3: at the start of a period a channel takes what PARA_UP has released. */
static void channel_period(nh_part *p, chip *c, int n) {
    ledc_channel *ch = &c->ledc.channels[n];
    uint32_t *r = &c->ledc.r[LEDC_CHANNEL * n];
    if (ch->asked) {
        ch->asked = false;
        ch->conf = r[LEDC_CONF0];
        ch->hpoint = r[LEDC_HPOINT];
        ch->duty = r[LEDC_DUTY];
        r[LEDC_CONF1] &= ~LEDC_DUTY_START;
        r[LEDC_DUTY_R] = ch->duty;
        ch->turn = 0;
    }
    const ledc_timer *t = &c->ledc.timers[ch->conf & 3];
    /* So many of 16 periods are one count longer. Which ones is not said; here they are spread. */
    uint32_t part = ch->duty & 15;
    bool longer = (ch->turn + 1) * part / 16 != ch->turn * part / 16;
    ch->turn = (ch->turn + 1) & 15;
    ch->up = ch->hpoint;
    ch->width = (ch->duty >> 4) + longer;
    if (ch->conf & LEDC_OUT_EN && ch->width && ch->up + ch->width > timer_counts(t))
        nh_fault(p, "the pulse of LEDC channel %d ends after its period, which is not modelled", n);
}

static void timer_period(nh_part *p, chip *c, int n) {
    ledc_timer *t = &c->ledc.timers[n];
    t->end = t->since + counts_time(c, t, t->first + timer_counts(t));
    wait_for(c, WAIT_LEDC_TIMER + n, t->end);
    for (int k = 0; k < LEDC_CHANNELS; k++) {
        uint32_t select = c->ledc.channels[k].asked ? c->ledc.r[LEDC_CHANNEL * k] : c->ledc.channels[k].conf;
        if ((select & 3) != (uint32_t)n)
            continue;
        channel_period(p, c, k);
        channel_plan(p, c, k);
    }
}

/* Takes over the settings and counts from 0. */
static void timer_take(nh_part *p, chip *c, int n) {
    ledc_timer *t = &c->ledc.timers[n];
    uint32_t conf = c->ledc.r[LEDC_TIMER + 2 * n];
    t->asked = false;
    t->divider = conf >> 4 & 0x3ffff;
    t->bits = conf & 15;
    t->since = c->now;
    t->first = 0;
    t->runs = !(conf & LEDC_RST) && t->divider >= 256 && t->bits && ledc_tick(c);
    if (!(conf & LEDC_RST) && (t->bits > 14 || (t->divider < 256 && t->bits)))
        nh_fault(p, "LEDC timer %d has %d bits and the divider %u/256; possible are 1 to 14 and 256 and more", n,
                 t->bits, (unsigned)t->divider);
    if (t->bits > 14)
        t->runs = false;
}

static void ledc_timer_due(nh_part *p, chip *c, int n) {
    ledc_timer *t = &c->ledc.timers[n];
    c->ledc.r[LEDC_RAW] |= BIT(n);
    if (t->asked) {
        timer_take(p, c, n);
    } else {
        t->first += timer_counts(t);
        if (!(t->first & 0xff)) { /* the pattern of the divider repeats, and nothing overflows */
            t->since = t->end;
            t->first = 0;
        }
    }
    if (t->runs)
        timer_period(p, c, n);
    ledc_irqs(c);
}

/* Another clock: all timers begin anew with it. */
static void ledc_clock(nh_part *p, chip *c) {
    if (ledc_tick(c) == c->ledc.tick)
        return;
    c->ledc.tick = ledc_tick(c);
    for (int n = 0; n < LEDC_TIMERS; n++) {
        timer_take(p, c, n);
        wait_for(c, WAIT_LEDC_TIMER + n, NEVER);
        if (c->ledc.timers[n].runs)
            timer_period(p, c, n);
    }
}

static uint32_t ledc_reads(const chip *c, uint32_t at) {
    if (at == LEDC_ST)
        return c->ledc.r[LEDC_RAW] & c->ledc.r[LEDC_ENA];
    const ledc_timer *t = &c->ledc.timers[(at - LEDC_TIMER) / 2];
    uint32_t count = 0;
    for (uint32_t bit = t->runs ? timer_counts(t) / 2 : 0; bit; bit /= 2)
        if (t->since + counts_time(c, t, t->first + count + bit) <= c->now)
            count += bit;
    return count;
}

static void ledc_timer_wrote(nh_part *p, chip *c, int n, uint32_t old, uint32_t value) {
    ledc_timer *t = &c->ledc.timers[n];
    c->ledc.r[LEDC_TIMER + 2 * n] = value & ~LEDC_TIMER_UP;
    if (value & LEDC_PAUSE)
        refuse(p, "a paused LEDC timer (LEDC_TIMERx_PAUSE)");
    if (value & LEDC_TIMER_UP)
        t->asked = true;
    if ((old ^ value) & LEDC_RST) {
        /* A timer in reset has no overflow that could bring settings into force, so they do so when it
         * is let go. */
        timer_take(p, c, n);
        wait_for(c, WAIT_LEDC_TIMER + n, NEVER);
        if (t->runs)
            timer_period(p, c, n);
    } else if (!t->runs && !(value & LEDC_RST) && t->asked) {
        timer_take(p, c, n);
        if (t->runs)
            timer_period(p, c, n);
    }
}

static void ledc_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    uint32_t *r = c->ledc.r;
    if (at < LEDC_CHANNEL * LEDC_CHANNELS) {
        int n = (int)at / LEDC_CHANNEL;
        uint32_t *of = &r[LEDC_CHANNEL * n];
        switch (at % LEDC_CHANNEL) {
        case LEDC_CONF0:
            r[at] = value & ~LEDC_CH_UP;
            if (value & LEDC_CH_UP) {
                if (of[LEDC_DUTY] != c->ledc.channels[n].duty && !(of[LEDC_CONF1] & LEDC_DUTY_START))
                    nh_fault(p, "LEDC channel %d gets another duty without LEDC_DUTY_START", n);
                c->ledc.channels[n].asked = true;
            }
            channel_plan(p, c, n);
            break;
        case LEDC_CONF1:
            if (value & LEDC_SCALE && value & LEDC_DUTY_START)
                refuse(p, "fading by the LEDC (LEDC_DUTY_SCALE_CHn)");
            break;
        }
    } else if (at - LEDC_TIMER < 2 * LEDC_TIMERS) {
        ledc_timer_wrote(p, c, (int)(at - LEDC_TIMER) / 2, old, value);
    } else if (at == LEDC_CLR) {
        r[LEDC_RAW] &= ~value;
    } else if (at == LEDC_CONF && (old ^ value) & 3) {
        if ((value & 3) == 2)
            refuse(p, "the LEDC with RC_FAST_CLK (LEDC_APB_CLK_SEL = 2)");
        ledc_clock(p, c);
    }
    ledc_irqs(c);
}

static void ledc_reset(nh_part *p, chip *c) {
    c->ledc.tick = 0;
    memset(c->ledc.timers, 0, sizeof c->ledc.timers);
    memset(c->ledc.channels, 0, sizeof c->ledc.channels);
    for (int n = 0; n < LEDC_TIMERS; n++)
        wait_for(c, WAIT_LEDC_TIMER + n, NEVER);
    for (int n = 0; n < LEDC_CHANNELS; n++) {
        wait_for(c, WAIT_LEDC_CHANNEL + n, NEVER);
        ledc_level(p, c, n, false);
    }
    ledc_irqs(c);
}
