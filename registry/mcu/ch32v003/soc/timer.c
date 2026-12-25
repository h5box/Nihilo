/* timer.c - TIM1 and TIM2 (RM chapters 10 and 11).
 *
 * The counter is not stepped. The state holds for the cycle `base`, and
 * timer_sync() takes it forward to now from event to event: the counter turns
 * over, or meets a compare register. An alarm is set for the next event that
 * somebody can notice, so an output that stands still costs nothing. */

enum {
    TIM_CTLR1 = 0x00,
    TIM_CTLR2 = 0x04,
    TIM_SMCFGR = 0x08,
    TIM_DMAINTENR = 0x0c,
    TIM_INTFR = 0x10,
    TIM_SWEVGR = 0x14,
    TIM_CHCTLR1 = 0x18,
    TIM_CHCTLR2 = 0x1c,
    TIM_CCER = 0x20,
    TIM_CNT = 0x24,
    TIM_PSC = 0x28,
    TIM_ATRLR = 0x2c,
    TIM_RPTCR = 0x30,
    TIM_CH1CVR = 0x34,
    TIM_CH4CVR = 0x40,
    TIM_BDTR = 0x44,
    TIM_DMACFGR = 0x48,
    TIM_DMAADR = 0x4c,
};
/* CTLR1 */
#define CEN BIT(0)
#define UDIS BIT(1)
#define URS BIT(2)
#define OPM BIT(3)
#define DIR BIT(4)
#define CMS (3u << 5)
#define CMS_DOWN BIT(5) /* compare flags while counting down */
#define CMS_UP BIT(6)
#define ARPE BIT(7)
/* CTLR2 */
#define CCPC BIT(0)
#define CCUS BIT(2)
#define CCDS BIT(3)
#define TI1S BIT(7)
/* SMCFGR */
#define SMS 7u
#define ECE BIT(14)
#define ETP BIT(15)
enum { INTERNAL, ENCODER_TI2, ENCODER_TI1, ENCODER_BOTH, RESTART, GATED, START, EXTERNAL };
/* INTFR; DMAINTENR has the enables of the interrupts in the same places and
 * those of the DMA requests 8 bits higher. */
#define UIF BIT(0)
#define CCIF(channel) BIT(1 + (channel))
#define CCIFS 0x1eu
#define COMIF BIT(5)
#define TIF BIT(6)
#define BIF BIT(7)
#define CCOF(channel) BIT(9 + (channel))
/* Other things that happen */
#define TURNED BIT(16)                    /* the counter has turned over */
#define REFS(channels) ((channels) << 17) /* OCxREF has changed */
#define TRGO BIT(21)
/* CHCTLR, for each channel */
#define CCS 3u
#define OCFE BIT(2)
#define OCPE BIT(3)
#define OCCE BIT(7)
#define OC_MODES 0x00707070u /* OCxM of the channels that CCPC covers */
/* CCER, for each channel */
#define CCE BIT(0)
#define CCP BIT(1)
#define CCNE BIT(2)
#define CCNP BIT(3)
#define OC_ENABLES 0x0555u
/* BDTR */
#define OSSI BIT(10)
#define OSSR BIT(11)
#define BKE BIT(12)
#define BKP BIT(13)
#define AOE BIT(14)
#define MOE BIT(15)

static uint32_t channel_mode(const timer *t, int channel) {
    return t->chctlr_now >> (8 * channel) & 0xff;
}

static uint32_t channel_enable(const timer *t, int channel) {
    return t->ccer_now >> (4 * channel) & 15;
}

static bool is_input(const timer *t, int channel) {
    return channel_mode(t, channel) & CCS;
}

/* ---------------------------------------------------------------- counter */

static bool centred(const timer *t) {
    return t->ctlr1 & CMS;
}

/* Counts until the counter starts anew or, centred, turns round. */
static uint32_t counts_to_turn(const timer *t) {
    if (centred(t)) {
        if (t->down)
            return t->cnt ? t->cnt : 1;
        return t->cnt < t->arr_now ? t->arr_now - t->cnt : 1;
    }
    if (t->down)
        return t->cnt + 1;
    return (t->cnt <= t->arr_now ? t->arr_now : 0xffff) - t->cnt + 1;
}

/* Counts until something happens. A compare value behind the counter gives a
 * huge distance, because the difference wraps. */
static uint32_t counts_to_event(const timer *t) {
    uint32_t first = counts_to_turn(t);
    for (int i = 0; i < 4; i++) {
        uint32_t far = t->down ? t->cnt - t->ccr_now[i] : t->ccr_now[i] - t->cnt;
        if (far && far < first)
            first = far;
    }
    return first;
}

static uint64_t time_of_count(const timer *t, uint32_t counts) {
    uint64_t pace = (uint64_t)t->psc_now + 1;
    return t->base + pace * counts - t->tick;
}

/* OCxREF after the counter has met the compare values of some channels. */
static uint8_t references(const timer *t, uint32_t met) {
    uint32_t ref = t->ref;
    for (int i = 0; i < 4; i++) {
        uint32_t bit = BIT(i), mode = channel_mode(t, i) >> 4 & 7;
        /* RM 10.4.7: "counting up, active when the counter falls below the compare
         * value; down-counting, inactive when it exceeds it" */
        bool pwm1 = t->down ? t->cnt <= t->ccr_now[i] : t->cnt < t->ccr_now[i];
        if (is_input(t, i))
            continue;
        if (mode == 4 || (mode == 2 && (met & bit)) || (mode == 6 && !pwm1) || (mode == 7 && pwm1))
            ref &= ~bit;
        else if (mode == 5 || (mode == 1 && (met & bit)) || mode == 6 || mode == 7)
            ref |= bit;
        else if (mode == 3)
            ref ^= met & bit;
    }
    return (uint8_t)ref;
}

/* Takes over new references and reports which have changed. */
static uint32_t refer(timer *t, uint32_t met) {
    uint8_t ref = references(t, met), changed = ref ^ t->ref;
    t->ref = ref;
    for (int i = 0; i < 4; i++)
        if (changed & BIT(i))
            t->turned[i] = t->base;
    return REFS((uint32_t)changed);
}

/* An update event, RM 10.4.1 at UDIS. */
static uint32_t update(timer *t) {
    if (t->ctlr1 & UDIS)
        return 0;
    t->psc_now = t->psc;
    t->arr_now = t->arr;
    t->repeat_left = t->repeat;
    for (int i = 0; i < 4; i++)
        t->ccr_now[i] = is_input(t, i) ? t->ccr_now[i] : t->ccr[i];
    if (t->ctlr1 & OPM)
        t->ctlr1 &= ~CEN;
    if ((t->bdtr & AOE) && !t->breaking)
        t->bdtr |= MOE;
    return UIF;
}

/* The counter has arrived where it starts anew or turns round. */
static uint32_t turn(timer *t) {
    uint32_t what = 0, top = t->arr_now;
    if (!centred(t) && !t->down && t->cnt > top) {
        t->cnt = 0; /* it had been put behind the reload value */
        return 0;
    }
    if (t->repeat_left)
        t->repeat_left--;
    else
        what = update(t);
    if (centred(t)) {
        t->cnt = t->down ? 0 : top;
        t->down = !t->down;
    } else {
        t->cnt = t->down ? t->arr_now : 0;
    }
    return what | TURNED;
}

/* Takes the counter to its next event, some counts away, and says what has
 * happened there. Touches nothing but the timer itself. */
static uint32_t next_event(timer *t, uint32_t counts, uint64_t at) {
    bool down = t->down, turns = counts == counts_to_turn(t);
    t->base = at;
    t->tick = 0;
    uint32_t what = 0, met = 0;
    if (turns)
        what = turn(t);
    else
        t->cnt = down ? t->cnt - counts : t->cnt + counts;
    /* RM 10.4.1, CMS: centred, some passes do not count. The turning points
     * belong to both directions. */
    bool counts_here = !centred(t) || turns || (t->ctlr1 & (down ? CMS_DOWN : CMS_UP));
    for (int i = 0; i < 4; i++) {
        if (is_input(t, i) || t->cnt != t->ccr_now[i])
            continue;
        met |= BIT(i);
        if (counts_here)
            what |= CCIF(i);
    }
    return what | refer(t, met);
}

/* One edge of an external clock. */
static uint32_t count_edge(timer *t, uint64_t at) {
    t->base = at;
    if (!(t->ctlr1 & CEN) || !t->arr_now || t->tick++ < t->psc_now)
        return 0;
    t->tick = 0;
    if (counts_to_event(t) == 1)
        return next_event(t, 1, at);
    t->cnt = t->down ? t->cnt - 1 : t->cnt + 1;
    return 0;
}

static bool timer_clocked(const chip *c, int n) {
    return n ? c->apb1_on & APB1_TIM2 : c->apb2_on & APB2_TIM1;
}

/* Whether HCLK drives the counter. RM 10.4.12: a reload value of 0 stops it. */
static bool runs(const timer *t) {
    uint32_t mode = t->smcfgr & SMS;
    if (!(t->ctlr1 & CEN) || !t->arr_now || (t->smcfgr & ECE))
        return false;
    return mode == INTERNAL || mode == RESTART || mode == START || (mode == GATED && t->trigger);
}

/* Cycles after which everything repeats, once the registers have been loaded. */
static uint64_t round_of(const timer *t) {
    uint64_t counts = centred(t) ? 2 * (uint64_t)t->arr_now : (uint64_t)t->arr_now + 1;
    return 2 * counts * ((uint64_t)t->psc_now + 1) * (t->repeat + 1);
}

/* ---------------------------------------------------------------- outputs */

/* RM 10.4.18, DTG, in cycles */
static uint64_t dead_time(const timer *t) {
    uint32_t g = t->bdtr & 0xff, step = 1u << (t->ctlr1 >> 8 & 3);
    if (g < 0x80)
        return (uint64_t)g * step;
    if (g < 0xc0)
        return (64ull + (g & 63)) * 2 * step;
    return (32ull + (g & 31)) * (g < 0xe0 ? 8 : 16) * step;
}

static nh_out level(bool high) {
    return high ? NH_HIGH : NH_LOW;
}

/* The outputs while MOE is clear: idle levels, RM 10.4.2, or nothing. */
static nh_out idle_out(const timer *t, uint64_t cycle, int channel, bool second, bool inactive) {
    if (!(t->bdtr & OSSI) || !(channel_enable(t, channel) & (CCE | CCNE)))
        return NH_Z;
    if (cycle < t->broke + dead_time(t))
        return level(inactive);
    return level(t->ctlr2 >> (8 + 2 * channel + second) & 1);
}

/* What OCx, or OCxN if `second`, does. With only one of the two enabled it
 * follows OCxREF, also OCxN: it is inverted only next to OCx. That is what
 * figure 10-3 shows and what the timers of the STM32 do, which this one
 * takes after down to the names of its bits. */
static nh_out timer_out(const chip *c, int n, int channel, bool second) {
    const timer *t = &c->tim[n];
    uint32_t enable = channel_enable(t, channel);
    uint32_t own = enable & (second ? CCNE : CCE), other = enable & (second ? CCE : CCNE);
    bool inactive = enable & (second ? CCNP : CCP), ref = t->ref & BIT(channel);
    if (is_input(t, channel))
        return NH_Z;
    if (n)
        return own ? level(ref != inactive) : NH_Z;
    if (!(t->bdtr & MOE))
        return idle_out(t, c->cycle, channel, second, inactive);
    if (!own)
        return other && (t->bdtr & OSSR) ? level(inactive) : NH_Z;
    if (!other)
        return level(ref != inactive);
    bool on = ref != second && c->cycle >= t->turned[channel] + dead_time(t);
    return level(on != inactive);
}

static void timer_pads(nh_part *p, chip *c, int n, uint32_t channels) {
    for (int i = 0; i < 4; i++) {
        if (!(channels & BIT(i)))
            continue;
        pad_refresh(p, c, timer_pad(c, n, i, false));
        if (!n && i < 3)
            pad_refresh(p, c, timer_pad(c, n, i, true));
    }
}

/* ------------------------------------------- what others get to know of it */

/* MMS, RM 10.4.2: whether TRGO rises with this. */
static bool triggers_others(const timer *t, uint32_t what) {
    uint32_t mode = t->ctlr2 >> 4 & 7;
    if (mode == 2)
        return what & UIF;
    if (mode == 3)
        return what & CCIF(0);
    return mode >= 4 && (what & REFS(BIT(mode - 4))) && (t->ref & BIT(mode - 4));
}

/* The happenings of timer n that start conversions, RM 9.3.3. */
static void timer_tells_adc(nh_part *p, chip *c, int n, uint32_t what) {
    if (triggers_others(&c->tim[n], what))
        adc_trigger(p, c, REGULAR, n ? 3 : 0);
    if (what & CCIF(0))
        adc_trigger(p, c, REGULAR, n ? 4 : 1);
    if (what & CCIF(1))
        adc_trigger(p, c, REGULAR, n ? 5 : 2);
    if (what & CCIF(2))
        adc_trigger(p, c, INJECTED, n ? 2 : 0);
    if (what & CCIF(3))
        adc_trigger(p, c, INJECTED, n ? 3 : 1);
}

static void timer_note(nh_part *p, chip *c, int n, uint32_t what) {
    timer *t = &c->tim[n];
    t->flags |= what & 0xffff;
    uint32_t requests = what & 0xff;
    if (t->ctlr2 & CCDS)
        requests = (requests & ~CCIFS) | (what & UIF ? CCIFS : 0);
    t->requests |= requests & t->dier >> 8;
    timer_tells_adc(p, c, n, what);
    timer_pads(p, c, n, what >> 17 & 15);
}

static void timer_irqs(chip *c, int n) {
    uint32_t on = c->tim[n].flags & c->tim[n].dier;
    if (n) {
        irq_line(c, IRQ_TIM2, on & (UIF | CCIFS | TIF));
        return;
    }
    irq_line(c, IRQ_TIM1_BREAK, on & BIF);
    irq_line(c, IRQ_TIM1_UPDATE, on & UIF);
    irq_line(c, IRQ_TIM1_TRIGGER, on & (TIF | COMIF));
    irq_line(c, IRQ_TIM1_COMPARE, on & CCIFS);
}

/* The happenings somebody waits for. */
static uint32_t watched(const chip *c, int n) {
    const timer *t = &c->tim[n];
    uint32_t requests = t->dier >> 8 & 0xff, adc = adc_listens(c, n), mode = t->ctlr2 >> 4 & 7;
    uint32_t watch = (t->dier & 0xff & ~t->flags) | requests | (adc & CCIFS);
    if ((t->ctlr2 & CCDS) && (requests & CCIFS))
        watch |= UIF;
    if (adc & TRGO)
        watch |= mode == 2 ? UIF : mode == 3 ? CCIF(0) : mode >= 4 ? REFS(BIT(mode - 4)) : 0;
    bool comes_back = !n && (t->bdtr & AOE) && !(t->bdtr & MOE) && !t->breaking;
    for (int i = 0; i < 4; i++) {
        if (!(channel_enable(t, i) & (CCE | CCNE)) || is_input(t, i))
            continue;
        if (n || (t->bdtr & MOE))
            watch |= REFS(BIT(i));
        else if (comes_back)
            watch |= UIF;
    }
    return watch;
}

/* When the next event that is watched takes place. It tries on a copy, for as
 * long as it takes until everything repeats. */
static uint64_t next_watched(const chip *c, int n) {
    uint32_t watch = watched(c, n);
    timer t = c->tim[n];
    if (!watch || !timer_clocked(c, n) || !runs(&t))
        return NEVER;
    for (uint32_t turns = 0; turns < 3 * (t.repeat + 1) + t.repeat_left && runs(&t);) {
        uint32_t counts = counts_to_event(&t);
        uint32_t what = next_event(&t, counts, time_of_count(&t, counts));
        if (what & watch)
            return t.base;
        turns += (what & TURNED) != 0;
    }
    return NEVER;
}

static uint64_t later_than(uint64_t now, uint64_t when, uint64_t best) {
    return when > now && when < best ? when : best;
}

static void timer_plan(chip *c, int n) {
    const timer *t = &c->tim[n];
    uint64_t when = next_watched(c, n), dead = n ? 0 : dead_time(t);
    for (int i = 0; dead && i < 3; i++)
        if ((channel_enable(t, i) & (CCE | CCNE)) == (CCE | CCNE))
            when = later_than(c->cycle, t->turned[i] + dead, when);
    if (dead && !(t->bdtr & MOE) && (t->bdtr & OSSI))
        when = later_than(c->cycle, t->broke + dead, when);
    for (int i = 0; i < 5; i++)
        if (t->settles[i] < when)
            when = t->settles[i];
    wait_for(c, WAIT_TIM1 + n, when);
    timer_irqs(c, n);
    if (t->requests)
        dma_look(c);
}

/* ------------------------------------------------------------ time passes */

/* The counter has turned over without having met a compare value above its top. STM32
 * timers set CCxIF there all the same; RM is silent. */
static void check_compares(nh_part *p, const timer *t) {
    uint32_t asked = (t->dier | t->dier >> 8) & CCIFS;
    for (int i = 0; i < 4; i++)
        if ((asked & CCIF(i)) && !is_input(t, i) && t->ccr_now[i] > t->arr_now)
            nh_fault(p,
                     "a timer is asked for an interrupt or a DMA request of channel %d, but its compare value %u is "
                     "above the reload value %u; what happens then is not documented",
                     i + 1, (unsigned)t->ccr_now[i], (unsigned)t->arr_now);
}

/* Leaves out whole rounds, all like the last one, which has ended at `at`. */
static void skip_rounds(timer *t, uint64_t at, uint64_t now) {
    uint64_t round = round_of(t), skipped = (now - at) / round * round;
    t->base += skipped;
    for (int i = 0; i < 4; i++)
        if (t->turned[i] + round > at)
            t->turned[i] += skipped;
}

/* Takes the state to now. Long spans in which nothing new happens are left
 * out once they repeat. */
static void timer_sync(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    uint64_t loaded = NEVER;
    while (timer_clocked(c, n) && runs(t)) {
        uint32_t counts = counts_to_event(t);
        uint64_t at = time_of_count(t, counts);
        if (at > c->cycle) {
            uint64_t clocks = c->cycle - t->base + t->tick, pace = (uint64_t)t->psc_now + 1;
            uint32_t passed = (uint32_t)(clocks / pace);
            t->cnt = t->down ? t->cnt - passed : t->cnt + passed;
            t->tick = (uint32_t)(clocks % pace);
            break;
        }
        uint32_t what = next_event(t, counts, at);
        if (what & TURNED)
            check_compares(p, t);
        timer_note(p, c, n, what);
        if (!(what & UIF) && !((what & TURNED) && (t->ctlr1 & UDIS)))
            continue;
        /* Centred, the way down from an earlier, higher top is not a part of the round. */
        if (loaded == NEVER)
            loaded = t->cnt <= t->arr_now ? at : NEVER;
        /* In the first round something may still happen that does not happen again. */
        else if (at - loaded >= 2 * round_of(t))
            skip_rounds(t, at, c->cycle);
    }
    t->base = c->cycle;
}

static void timer_due(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    timer_sync(p, c, n);
    /* An output that has waited for its dead time, or for its idle level. */
    for (int i = 0; !n && i < 3; i++)
        if ((channel_enable(t, i) & (CCE | CCNE)) == (CCE | CCNE) || !(t->bdtr & MOE))
            timer_pads(p, c, n, BIT(i));
    for (int i = 0; i < 5; i++)
        if (t->settles[i] <= c->cycle)
            input_settles(p, c, n, i);
    timer_plan(c, n);
}

/* ----------------------------------------------------------------- inputs */

/* RM 10.4.3, ETF, and 10.4.7, ICxF: cycles for which a new level has to last. */
static uint64_t filter_time(const timer *t, uint32_t code) {
    static const uint8_t samples[] = {0, 2, 4, 8, 6, 8, 6, 8, 6, 8, 5, 6, 8, 5, 6, 8};
    static const uint8_t spacing[] = {0, 1, 1, 1, 2, 2, 4, 4, 8, 8, 16, 16, 16, 32, 32, 32};
    uint32_t unit = code < 4 ? 1 : 1u << (t->ctlr1 >> 8 & 3);
    return (uint64_t)samples[code] * spacing[code] * unit;
}

static void capture(nh_part *p, chip *c, int n, int channel) {
    timer *t = &c->tim[n];
    if (t->flags & CCIF(channel))
        t->flags |= CCOF(channel);
    t->ccr[channel] = t->cnt;
    timer_note(p, c, n, CCIF(channel));
}

/* Channel x listens to its own input or to that of its neighbour. */
static void captures(nh_part *p, chip *c, int n, int input, bool high) {
    timer *t = &c->tim[n];
    for (int i = 0; i < 4; i++) {
        uint32_t from = channel_mode(t, i) & CCS, enable = channel_enable(t, i);
        if (!(enable & CCE) || !((from == 1 && input == i) || (from == 2 && input == (i ^ 1))))
            continue;
        if (high == ((enable & CCP) != 0))
            continue;
        uint32_t every = 1u << (channel_mode(t, i) >> 2 & 3);
        if (++t->captured[i] < every)
            continue;
        t->captured[i] = 0;
        capture(p, c, n, i);
    }
}

/* UG, and what a trigger does in reset mode: RM 10.4.6. */
static void restart(nh_part *p, chip *c, int n, bool by_software) {
    timer *t = &c->tim[n];
    uint32_t cen = t->ctlr1 & CEN, what = update(t);
    if (by_software)
        t->ctlr1 |= cen; /* RM 10.3.8: OPM stops the counter when it turns over */
    if (centred(t))
        t->down = false;
    t->cnt = t->down ? t->arr_now : 0;
    t->tick = 0;
    if (t->ctlr1 & URS)
        what &= ~UIF;
    if ((t->ctlr2 >> 4 & 7) == 0)
        adc_trigger(p, c, REGULAR, n ? 3 : 0);
    timer_note(p, c, n, what | refer(t, 0));
}

static void commutate(nh_part *p, chip *c) {
    timer *t = &c->tim[0];
    t->chctlr_now = t->chctlr;
    t->ccer_now = t->ccer;
    timer_note(p, c, 0, COMIF);
}

/* An edge of the trigger input, TRGI. */
static void timer_trigger(nh_part *p, chip *c, int n, bool high) {
    timer *t = &c->tim[n];
    uint32_t mode = t->smcfgr & SMS;
    t->trigger = high;
    if (!mode || (!high && mode != GATED))
        return;
    timer_note(p, c, n, TIF);
    if (!n && (t->ctlr2 & (CCPC | CCUS)) == (CCPC | CCUS) && high)
        commutate(p, c);
    if (mode == RESTART)
        restart(p, c, n, false);
    else if (mode == START)
        t->ctlr1 |= CEN;
    else if (mode == EXTERNAL && !(t->smcfgr & ECE))
        timer_note(p, c, n, count_edge(t, c->cycle));
}

/* RM table 10-1; both inputs after their polarity. */
static void encoder(nh_part *p, chip *c, int n, int input) {
    timer *t = &c->tim[n];
    uint32_t mode = t->smcfgr & SMS;
    if (input > 1 || !(mode & (input ? ENCODER_TI2 : ENCODER_TI1)) || mode > ENCODER_BOTH)
        return;
    bool one = ((t->input & BIT(0)) != 0) != ((t->ccer & CCP) != 0);
    bool two = ((t->input & BIT(1)) != 0) != ((t->ccer & CCP << 4) != 0);
    t->down = input ? one != two : one == two;
    timer_note(p, c, n, count_edge(t, c->cycle));
}

/* The level that lets the counter run in gated mode, RM 10.4.3 at SMS. */
static bool trigger_level(const timer *t) {
    uint32_t source = t->smcfgr >> 4 & 7;
    if (source == 7)
        return ((t->input & BIT(4)) != 0) != ((t->smcfgr & ETP) != 0);
    int input = source == 6;
    return source >= 5 && ((t->input & BIT(input)) != 0) != ((t->ccer >> (4 * input) & CCP) != 0);
}

/* RM 10.4.3, TS: which input is the trigger. */
static void slave(nh_part *p, chip *c, int n, int input, bool high) {
    timer *t = &c->tim[n];
    uint32_t source = t->smcfgr >> 4 & 7;
    if (source == 4 && input == 0) {
        timer_trigger(p, c, n, true);
        t->trigger = false;
    } else if ((source == 5 && input == 0) || (source == 6 && input == 1)) {
        timer_trigger(p, c, n, high != ((t->ccer >> (4 * input) & CCP) != 0));
    }
}

static void external_edge(nh_part *p, chip *c, int n, bool high) {
    timer *t = &c->tim[n];
    bool active = high != ((t->smcfgr & ETP) != 0);
    uint32_t every = 1u << (t->smcfgr >> 12 & 3);
    if (active && ++t->divided < every)
        return;
    if (active)
        t->divided = 0;
    if ((t->smcfgr & ECE) && active)
        timer_note(p, c, n, count_edge(t, c->cycle));
    if ((t->smcfgr >> 4 & 7) == 7)
        timer_trigger(p, c, n, active);
}

/* A level has passed the filter of its input. The state is that of now. */
static void input_settles(nh_part *p, chip *c, int n, int input) {
    timer *t = &c->tim[n];
    t->settles[input] = NEVER;
    t->input ^= BIT(input);
    bool high = t->input & BIT(input);
    if (input == 4) {
        external_edge(p, c, n, high);
        return;
    }
    encoder(p, c, n, input);
    captures(p, c, n, input, high);
    slave(p, c, n, input, high);
}

/* A new level at an input, before the filter: 0 to 3 for CHx, 4 for ETR. */
static void timer_input(nh_part *p, chip *c, int n, int input, bool high) {
    timer *t = &c->tim[n];
    if (high == ((t->raw & BIT(input)) != 0) || !timer_clocked(c, n))
        return;
    t->raw ^= BIT(input);
    /* RM 10.4.2, TI1S: the first three inputs, combined by exclusive or */
    if ((t->ctlr2 & TI1S) && input < 3) {
        high = __builtin_parity(t->raw & 7);
        input = 0;
    }
    timer_sync(p, c, n);
    uint32_t code = input == 4 ? t->smcfgr >> 8 & 15 : is_input(t, input) ? channel_mode(t, input) >> 4 : 0;
    if (high == ((t->input & BIT(input)) != 0))
        t->settles[input] = NEVER;
    else if (code)
        t->settles[input] = c->cycle + filter_time(t, code);
    else
        input_settles(p, c, n, input);
    timer_plan(c, n);
}

/* RM 10.3.7 */
static void stop_outputs(nh_part *p, chip *c) {
    timer *t = &c->tim[0];
    t->bdtr &= ~MOE;
    t->broke = c->cycle;
    timer_note(p, c, 0, BIF);
    timer_pads(p, c, 0, 15);
}

static bool timer_may_break(const chip *c) {
    return c->tim[0].bdtr & BKE;
}
static void timer_break(nh_part *p, chip *c, bool high) {
    timer *t = &c->tim[0];
    bool active = timer_may_break(c) && high == ((t->bdtr & BKP) != 0);
    if (active == t->breaking || !timer_clocked(c, 0))
        return;
    timer_sync(p, c, 0);
    t->breaking = active;
    if (active)
        stop_outputs(p, c);
    timer_plan(c, 0);
}

/* -------------------------------------------------------------- registers */

static void timer_init(timer *t) {
    t->arr = t->arr_now = 0xffff;
    for (int i = 0; i < 5; i++)
        t->settles[i] = NEVER;
}

static void timer_reset(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    *t = (timer){.base = c->cycle, .raw = t->raw, .input = t->raw};
    timer_init(t);
    timer_pads(p, c, n, 15);
    timer_plan(c, n);
}

/* The cycle after `counts` counts, if the clock drives the counter. */
static uint64_t count_at(const chip *c, int n, uint32_t counts) {
    const timer *t = &c->tim[n];
    return timer_clocked(c, n) && runs(t) ? time_of_count(t, counts) : NEVER;
}

static uint32_t timer_read(nh_part *p, chip *c, int n, uint32_t reg) {
    timer *t = &c->tim[n];
    bool calm = count_at(c, n, counts_to_event(t)) > c->cycle; /* nothing happens in timer_sync() */
    timer_sync(p, c, n);
    timer_plan(c, n);
    if (calm && !(reg >= TIM_CH1CVR && reg <= TIM_CH4CVR))
        stays(p, c, count_at(c, n, reg == TIM_CNT ? 1 : counts_to_event(t)));
    if (n && reg == TIM_RPTCR) {
        no_register(p, "TIM2", reg);
        return 0;
    }
    if (reg >= TIM_CH1CVR && reg <= TIM_CH4CVR) {
        int channel = (int)(reg - TIM_CH1CVR) / 4;
        if (is_input(t, channel))
            t->flags &= ~CCIF(channel); /* RM 10.4.5 */
        timer_irqs(c, n);
        return t->ccr[channel];
    }
    switch (reg) {
    case TIM_CTLR1:
        return (t->ctlr1 & ~DIR) | (t->down ? DIR : 0);
    case TIM_CTLR2:
        return t->ctlr2;
    case TIM_SMCFGR:
        return t->smcfgr;
    case TIM_DMAINTENR:
        return t->dier;
    case TIM_INTFR:
        return t->flags;
    case TIM_SWEVGR:
        return 0;
    case TIM_DMACFGR:
        return t->dmacfgr;
    case TIM_DMAADR: /* RM 10.4.20: without a setting it shows CTLR1 */
        if (t->dmacfgr || t->ctlr1)
            refuse(p, "a burst of a timer's DMA requests (TIMx_DMAADR)");
        return 0;
    case TIM_CHCTLR1:
        return t->chctlr & 0xffff;
    case TIM_CHCTLR2:
        return t->chctlr >> 16;
    case TIM_CCER:
        return t->ccer;
    case TIM_CNT:
        return t->cnt;
    case TIM_PSC:
        return t->psc;
    case TIM_ATRLR:
        return t->arr;
    case TIM_RPTCR:
        return t->repeat;
    case TIM_BDTR:
        return t->bdtr;
    }
    no_register(p, n ? "TIM2" : "TIM1", reg);
    return 0;
}

static void write_ctlr1(nh_part *p, timer *t, uint32_t value) {
    if (value & (BIT(14) | BIT(15)))
        refuse(p, "CAPOV and CAPLVL in TIMx_CTLR1");
    if ((t->ctlr1 & CEN) && !(t->ctlr1 & CMS) && (value & CMS))
        nh_fault(p, "a running timer is switched to centre-aligned mode (RM 10.4.1)");
    t->ctlr1 = value & 0x03ff;
    uint32_t mode = t->smcfgr & SMS;
    if (!(value & CMS) && !(mode >= ENCODER_TI2 && mode <= ENCODER_BOTH))
        t->down = value & DIR;
    if (!(value & ARPE))
        t->arr_now = t->arr;
}

static void write_smcfgr(nh_part *p, timer *t, uint32_t value) {
    uint32_t mode = value & SMS, source = value >> 4 & 7;
    if (mode >= RESTART && source < 4)
        refuse(p, "one timer as trigger of the other (TS = ITRx in TIMx_SMCFGR)");
    if ((t->smcfgr & SMS) && mode && ((value ^ t->smcfgr) & 0x70))
        nh_fault(p, "TS in TIMx_SMCFGR changes while a slave mode is selected (RM 10.4.3)");
    /* MSM only waits for a slave timer (RM 10.4.3), and those are refused above. */
    t->smcfgr = value & 0xfff7;
}

/* RM 10.4.7: OCxFE lets a trigger act on an output sooner. It says nothing where no trigger is chosen. */
static void quick_outputs(nh_part *p, const timer *t) {
    for (int i = 0; i < 4 && t->smcfgr & 0x77; i++)
        if (!(t->chctlr >> 8 * i & CCS) && t->chctlr >> 8 * i & OCFE)
            refuse(p, "an output that a trigger speeds up (OCxFE in TIMx_CHCTLRx)");
}

static void write_chctlr(nh_part *p, timer *t, int first, uint32_t value) {
    uint32_t old = t->chctlr;
    t->chctlr = first ? (old & 0xffff) | value << 16 : (old & 0xffff0000) | value;
    for (int i = first; i < first + 2; i++) {
        uint32_t now = t->chctlr >> (8 * i) & 0xff, before = old >> (8 * i) & 0xff;
        if (((now ^ before) & CCS) && (t->ccer >> (4 * i) & CCE))
            nh_fault(p, "CC%dS in TIMx_CHCTLRx changes while the channel is on (RM 10.4.7)", i + 1);
        if ((now & CCS) == CCS)
            refuse(p, "TRC as input of a capture channel (CCxS = 11b)");
        if (!(now & CCS) && (now & OCCE))
            refuse(p, "OCxCE in TIMx_CHCTLRx");
        if (!(now & CCS) && !(now & OCPE))
            t->ccr_now[i] = t->ccr[i];
    }
    if (t->ctlr2 & CCPC)
        t->chctlr_now = (t->chctlr & ~OC_MODES) | (t->chctlr_now & OC_MODES);
    else
        t->chctlr_now = t->chctlr;
    quick_outputs(p, t);
}

static void write_ccer(timer *t, uint32_t value) {
    t->ccer = value;
    t->ccer_now = t->ctlr2 & CCPC ? (value & ~OC_ENABLES) | (t->ccer_now & OC_ENABLES) : value;
    for (int i = 0; i < 4; i++)
        if (!(value >> (4 * i) & CCE))
            t->captured[i] = 0; /* RM 10.4.7, ICxPSC */
}

/* RM 10.4.18: LOCK is written once, and closes more and more bits. */
static void write_bdtr(nh_part *p, chip *c, uint32_t value) {
    timer *t = &c->tim[0];
    uint32_t lock = t->bdtr >> 8 & 3, fixed = 0;
    if (t->locked)
        fixed |= 3 << 8;
    if (lock >= 1)
        fixed |= 0xff | BKE | BKP | AOE;
    if (lock >= 2)
        fixed |= OSSR | OSSI;
    if ((value ^ t->bdtr) & fixed & ~(3u << 8))
        nh_fault(p, "TIM1_BDTR is locked at level %u and keeps some bits (RM 10.4.18)", (unsigned)lock);
    bool was_on = t->bdtr & MOE;
    t->bdtr = (value & ~fixed) | (t->bdtr & fixed);
    t->locked = t->bdtr & (3u << 8);
    timer_break(p, c, c->seen & BIT(tim1_map(c)[T1_BKIN]));
    if (t->breaking)
        t->bdtr &= ~MOE;
    if (was_on && !(t->bdtr & MOE) && !t->breaking)
        t->broke = c->cycle;
}

static void timer_generate(nh_part *p, chip *c, int n, uint32_t value) {
    timer *t = &c->tim[n];
    for (int i = 0; i < 4; i++) {
        if (!(value & CCIF(i)))
            continue;
        if (is_input(t, i))
            capture(p, c, n, i);
        else
            timer_note(p, c, n, CCIF(i));
    }
    if (value & TIF)
        timer_note(p, c, n, TIF);
    if (!n && (value & COMIF))
        commutate(p, c);
    if (!n && (value & BIF))
        stop_outputs(p, c);
    if (value & UIF)
        restart(p, c, n, true);
}

static void write_count_register(timer *t, uint32_t reg, uint32_t value) {
    int channel = (int)(reg - TIM_CH1CVR) / 4;
    if (reg == TIM_CNT) {
        t->cnt = value;
    } else if (reg == TIM_PSC) {
        t->psc = value;
    } else if (reg == TIM_RPTCR) {
        t->repeat = value & 0xff;
    } else if (reg == TIM_ATRLR) {
        t->arr = value;
        if (!(t->ctlr1 & ARPE))
            t->arr_now = value;
    } else if (!is_input(t, channel)) {
        t->ccr[channel] = value;
        if (!(channel_mode(t, channel) & OCPE))
            t->ccr_now[channel] = value;
    }
}

static void timer_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value) {
    timer *t = &c->tim[n];
    timer_sync(p, c, n);
    switch (reg) {
    case TIM_CTLR1:
        write_ctlr1(p, t, value);
        break;
    case TIM_CTLR2:
        if (((value ^ t->ctlr2) & 0x7f00) && (t->bdtr >> 8 & 3))
            nh_fault(p, "the idle levels in TIM1_CTLR2 are locked (RM 10.4.2)");
        t->ctlr2 = value & (n ? 0xf8 : 0x7ffd);
        break;
    case TIM_SMCFGR:
        write_smcfgr(p, t, value);
        quick_outputs(p, t);
        t->trigger = trigger_level(t);
        break;
    case TIM_DMAINTENR:
        t->dier = value & (n ? 0x5f5f : 0x7fff);
        t->requests &= t->dier >> 8;
        break;
    case TIM_INTFR:
        t->flags &= value;
        if (t->breaking)
            t->flags |= BIF;
        break;
    case TIM_SWEVGR:
        timer_generate(p, c, n, value);
        break;
    case TIM_CHCTLR1:
    case TIM_CHCTLR2:
        write_chctlr(p, t, reg == TIM_CHCTLR1 ? 0 : 2, value);
        break;
    case TIM_CCER:
        write_ccer(t, value & (n ? 0x3333 : 0x3fff));
        t->trigger = trigger_level(t);
        break;
    case TIM_CNT:
    case TIM_PSC:
    case TIM_ATRLR:
    case TIM_RPTCR:
    case TIM_CH1CVR:
    case TIM_CH1CVR + 4:
    case TIM_CH1CVR + 8:
    case TIM_CH4CVR:
        if (n && reg == TIM_RPTCR)
            no_register(p, "TIM2", reg);
        else
            write_count_register(t, reg, value);
        break;
    case TIM_BDTR:
        /* TIM2 has none, but WCH's TIM_CtrlPWMOutputs(TIM2) in its examples writes it. */
        if (!n)
            write_bdtr(p, c, value);
        break;
    case TIM_DMACFGR: /* RM 10.4.19: what it says counts once somebody uses TIMx_DMAADR */
        t->dmacfgr = value & 0x1f1f;
        break;
    case TIM_DMAADR:
        refuse(p, "a burst of a timer's DMA requests (TIMx_DMAADR)");
        break;
    default:
        no_register(p, n ? "TIM2" : "TIM1", reg);
    }
    timer_note(p, c, n, refer(t, 0));
    timer_pads(p, c, n, 15);
    timer_plan(c, n);
}
