/* timer.c - the timers: advanced (TIM1, TIM8; RM chapter 17), general-purpose (TIM2 to TIM5, chapter
 * 18; TIM9 to TIM14, chapter 19) and basic (TIM6, TIM7, chapter 20). They differ in what they have,
 * see TIMER_LIST of the chip; citations are of chapter 17 unless they say otherwise.
 *
 * The counter is not stepped. The state holds for the cycle `base` of HCLK, and timer_sync() takes it
 * forward to now from event to event: the counter turns over, or meets a compare register. An alarm
 * is set for the next event that somebody can notice, so an output that stands still costs nothing.
 *
 * Not published and not modelled: the counter starts one clock after CEN is set (17.3.1), and
 * triggers between timers and to converters need a few clocks. Here both happen at once. */

enum {
    TIM_CR1 = 0x00,
    TIM_CR2 = 0x04,
    TIM_SMCR = 0x08,
    TIM_DIER = 0x0c,
    TIM_SR = 0x10,
    TIM_EGR = 0x14,
    TIM_CCMR1 = 0x18,
    TIM_CCMR2 = 0x1c,
    TIM_CCER = 0x20,
    TIM_CNT = 0x24,
    TIM_PSC = 0x28,
    TIM_ARR = 0x2c,
    TIM_RCR = 0x30,
    TIM_CCR1 = 0x34,
    TIM_CCR4 = 0x40,
    TIM_BDTR = 0x44,
    TIM_DCR = 0x48,
    TIM_DMAR = 0x4c,
    TIM_OR = 0x50,
};
/* CR1 */
#define CEN BIT(0)
#define UDIS BIT(1)
#define URS BIT(2)
#define OPM BIT(3)
#define DIR BIT(4)
#define CMS (3u << 5)
#define CMS_DOWN BIT(5) /* compare flags while counting down */
#define CMS_UP BIT(6)
#define ARPE BIT(7)
/* CR2 */
#define CCPC BIT(0)
#define CCUS BIT(2)
#define CCDS BIT(3)
#define TI1S BIT(7)
/* SMCR */
#define ECE BIT(14)
#define ETP BIT(15)
enum { INTERNAL, ENCODER_TI1, ENCODER_TI2, ENCODER_BOTH, RESTART, GATED, START, EXTERNAL };
enum { TI1_EDGES = 4, TI1_LEVEL, TI2_LEVEL, FROM_ETR }; /* TS; the others are timers */
/* SR, and the enables of the interrupts in DIER; those of the DMA requests are 8 bits higher. */
#define UIF BIT(0)
#define CCIF(channel) BIT(1 + (channel))
#define CCIFS 0x1eu
#define COMIF BIT(5)
#define TIF BIT(6)
#define BIF BIT(7)
#define CCOF(channel) BIT(9 + (channel))
/* Other things that happen */
#define TURNED BIT(24)                    /* the counter has turned over */
#define REFS(channels) ((channels) << 25) /* OCxREF has changed, for four channels */
#define ANEW BIT(31)                      /* UG or a trigger has put the counter to its start */
/* CCMR, for each channel */
#define CC_SELECT 3u
#define OCFE BIT(2)
#define OCPE BIT(3)
#define OCCE BIT(7)
/* The bits of OCxM that CCPC covers, those of a channel with a complementary output */
#define OC_MODES 0x7070u
/* CCER, for each channel */
#define CCE BIT(0)
#define CCP BIT(1)
#define CCNE BIT(2)
#define CCNP BIT(3)
#define OC_ENABLES 0x5555u
/* BDTR */
#define OSSI BIT(10)
#define OSSR BIT(11)
#define BKE BIT(12)
#define BKP BIT(13)
#define AOE BIT(14)
#define MOE BIT(15)

enum { INPUT_ETR = 4, INPUT_BREAK }; /* behind the four channels */

/* What a timer has. The others count in one direction only, up. */
typedef struct timer_traits {
    uint8_t block, channels, complementary;
    bool wide, centred, slave;
    uint8_t irq_break, irq_update, irq_trigger, irq_compare;
    uint8_t dma; /* the first of its requests, in the order of the bits of SR; 0 for none */
    const char *name;
} timer_traits;
#define TRAITS(name, channels, complementary, wide, centred, slave, bi, ui, ti, ci, dma)                               \
    {B_##name, channels, complementary, wide, centred, slave, IRQ_##bi, IRQ_##ui, IRQ_##ti, IRQ_##ci, dma, #name},
static const timer_traits traits[TIMERS] = {TIMER_LIST(TRAITS)};

/* TIM1 and TIM8: MOE, breaks, dead times and the repetition counter come with the complementary outputs. */
static bool advanced(const timer_traits *has) {
    return has->complementary;
}

/* The flags that SR of a timer has */
static uint32_t flags_of(const timer_traits *has) {
    uint32_t mask = UIF | (advanced(has) ? COMIF | BIF : 0) | (has->slave ? TIF : 0);
    for (int i = 0; i < has->channels; i++)
        mask |= CCIF(i) | CCOF(i);
    return mask;
}

static uint32_t channel_mode(const timer *t, int channel) {
    return t->ccmr_now[channel >> 1] >> 8 * (channel & 1) & 0xff;
}

/* OCxM */
static uint32_t compare_mode(const timer *t, int channel) {
    return channel_mode(t, channel) >> 4 & 7;
}

static uint32_t channel_enable(const timer *t, int channel) {
    return t->ccer_now >> 4 * channel & 15;
}

static bool is_input(const timer *t, int channel) {
    return channel_mode(t, channel) & CC_SELECT;
}

static uint32_t slave_mode(const timer *t) {
    return t->smcr & 7;
}

/* TS */
static uint32_t trigger_source(const timer *t) {
    return t->smcr >> 4 & 7;
}

/* ---------------------------------------------------------------- counter */

static bool centred(const timer *t) {
    return t->cr1 & CMS;
}

/* Counts until the counter starts anew or, centred, turns round. */
static uint64_t counts_to_turn(const timer *t) {
    if (centred(t)) {
        if (t->down)
            return t->cnt ? t->cnt : 1;
        return t->cnt < t->arr_now ? t->arr_now - t->cnt : 1;
    }
    if (t->down)
        return (uint64_t)t->cnt + 1;
    return (uint64_t)(t->cnt <= t->arr_now ? t->arr_now : t->top) - t->cnt + 1;
}

/* Counts until something happens. A compare value behind the counter gives a huge distance, because
 * the difference wraps. */
static uint64_t counts_to_event(const timer *t) {
    uint64_t first = counts_to_turn(t);
    for (int i = 0; i < 4; i++) {
        uint32_t far = t->down ? t->cnt - t->ccr_now[i] : t->ccr_now[i] - t->cnt;
        if (far && far < first)
            first = far;
    }
    return first;
}

static uint64_t time_of_count(const timer *t, uint64_t counts) {
    uint64_t pace = (uint64_t)(t->psc_now + 1) * t->divider;
    return t->base + pace * counts - t->tick;
}

/* OCxREF after the counter has met the compare values of some channels. */
static uint8_t references(const timer *t, uint32_t met) {
    uint32_t ref = t->ref;
    for (int i = 0; i < 4; i++) {
        uint32_t bit = BIT(i), mode = compare_mode(t, i);
        if (is_input(t, i))
            continue;
        /* 17.4.7: "In upcounting, channel 1 is active as long as TIMx_CNT<TIMx_CCR1 else inactive. In
         * downcounting, channel 1 is inactive as long as TIMx_CNT>TIMx_CCR1 else active" */
        bool pwm1 = t->down ? t->cnt <= t->ccr_now[i] : t->cnt < t->ccr_now[i];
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

/* An update event, 17.3.2 */
static uint32_t update(timer *t) {
    if (t->cr1 & UDIS)
        return 0;
    t->psc_now = t->psc;
    t->arr_now = t->arr;
    t->repeat_left = t->repeat;
    for (int i = 0; i < 4; i++)
        t->ccr_now[i] = is_input(t, i) ? t->ccr_now[i] : t->ccr[i] & t->top;
    if (t->cr1 & OPM)
        t->cr1 &= ~CEN;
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
    /* 17.4.5, CC1IF: with a compare value above the reload value the flag comes with the overflow, or
     * with the underflow while counting down. */
    if (!centred(t) || !t->down)
        for (int i = 0; i < 4; i++)
            if (!is_input(t, i) && t->ccr_now[i] > top)
                what |= CCIF(i);
    if (t->repeat_left)
        t->repeat_left--;
    else
        what |= update(t);
    if (centred(t)) {
        /* 17.3.2: "if the update source is a counter overflow, the autoreload is updated before the
         * counter is reloaded" */
        t->cnt = t->down ? 0 : t->arr_now;
        t->down = !t->down;
    } else {
        t->cnt = t->down ? t->arr_now : 0;
    }
    return what | TURNED;
}

/* Takes the counter to its next event, some counts away, and says what has happened there. Touches
 * nothing but the timer itself. */
static uint32_t next_event(timer *t, uint64_t counts, uint64_t at) {
    bool down = t->down, turns = counts == counts_to_turn(t);
    t->base = at;
    t->tick = 0;
    uint32_t what = 0, met = 0;
    if (turns)
        what = turn(t);
    else
        t->cnt = down ? t->cnt - (uint32_t)counts : t->cnt + (uint32_t)counts;
    /* 17.4.1, CMS: centred, some passes do not count. The turning points belong to both. */
    bool counts_here = !centred(t) || turns || (t->cr1 & (down ? CMS_DOWN : CMS_UP));
    for (int i = 0; i < 4; i++) {
        if (is_input(t, i) || t->cnt != t->ccr_now[i])
            continue;
        met |= BIT(i);
        if (counts_here)
            what |= CCIF(i);
    }
    return what | refer(t, met);
}

/* One edge of an external clock */
static uint32_t count_edge(timer *t, uint64_t at) {
    t->base = at;
    if (!(t->cr1 & CEN) || !t->arr_now || t->tick++ < t->psc_now)
        return 0;
    t->tick = 0;
    if (counts_to_event(t) == 1)
        return next_event(t, 1, at);
    t->cnt = t->down ? t->cnt - 1 : t->cnt + 1;
    return 0;
}

/* Whether the clock of the chip drives the counter. 17.4.12: a reload value of 0 stops it. */
static bool runs(const timer *t) {
    uint32_t mode = slave_mode(t);
    if (!t->clocked || !(t->cr1 & CEN) || !t->arr_now || (t->smcr & ECE))
        return false;
    return mode == INTERNAL || mode == RESTART || mode == START || (mode == GATED && t->trigger);
}

/* Cycles after which everything repeats, once the registers have been loaded */
static uint64_t round_of(const timer *t) {
    uint64_t counts = centred(t) ? 2 * (uint64_t)t->arr_now : (uint64_t)t->arr_now + 1;
    return 2 * counts * (t->psc_now + 1) * t->divider * (t->repeat + 1);
}

/* ---------------------------------------------------------------- outputs */

/* 17.4.18, DTG, in cycles */
static uint64_t dead_time(const timer *t) {
    uint32_t g = t->bdtr & 0xff;
    uint64_t step = (uint64_t)t->divider << (t->cr1 >> 8 & 3);
    if (g < 0x80)
        return g * step;
    if (g < 0xc0)
        return (64ull + (g & 63)) * 2 * step;
    return (32ull + (g & 31)) * (g < 0xe0 ? 8 : 16) * step;
}

static nh_out level(bool high) {
    return high ? NH_HIGH : NH_LOW;
}

/* The outputs while MOE is clear, table 96: at first inactive, after the dead time at their idle levels. */
static nh_out idle_out(const timer *t, uint64_t cycle, int channel, bool second, bool inactive) {
    if (!(t->bdtr & OSSI) || !(channel_enable(t, channel) & (CCE | CCNE)))
        return NH_Z;
    uint32_t idle = t->cr2 >> (8 + 2 * channel) & 3, polarity = channel_enable(t, channel);
    if (cycle < t->broke + dead_time(t))
        return level(inactive);
    /* They never go to their active levels together. */
    bool both = (idle & 1) != ((polarity & CCP) != 0) && (idle >> 1) != ((polarity & CCNP) != 0);
    return level(both ? inactive : idle >> second & 1);
}

/* What OCx, or OCxN if `second`, does: 17.3.11 and table 96 */
static nh_out timer_level(const chip *c, int n, int channel, bool second) {
    const timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    uint32_t enable = channel_enable(t, channel);
    uint32_t own = enable & (second ? CCNE : CCE), other = enable & (second ? CCE : CCNE);
    bool inactive = enable & (second ? CCNP : CCP), ref = t->ref & BIT(channel);
    if (is_input(t, channel) || !t->clocked)
        return NH_Z;
    if (!advanced(has))
        return own ? level(ref != inactive) : NH_Z;
    if (!(t->bdtr & MOE))
        return idle_out(t, c->cycle, channel, second, inactive);
    if (!own)
        return other && (t->bdtr & OSSR) ? level(inactive) : NH_Z;
    if (!other || channel >= has->complementary)
        return level(ref != inactive);
    bool on = ref != second && c->cycle >= t->turned[channel] + dead_time(t);
    return level(on != inactive);
}

static nh_out timer_out(chip *c, int n, int signal) {
    if (signal <= SIG_CH4)
        return signal < traits[n].channels ? timer_level(c, n, signal, false) : NH_Z;
    if (signal <= SIG_CH3N)
        return signal - SIG_CH1N < traits[n].complementary ? timer_level(c, n, signal - SIG_CH1N, true) : NH_Z;
    return NH_Z;
}

/* ------------------------------------------- what others get to know of it */

/* Names of what a timer tells: OC1 to OC4, then */
enum { TELLS_TRGO = 4 };

/* A trigger output shows either a level or only that something has happened; 17.4.2, MMS. */
static uint32_t trigger_events(uint32_t mode) {
    switch (mode) {
    case 0:
        return ANEW;
    case 1:
        return 0; /* CEN, which only software and triggers change */
    case 2:
        return UIF;
    case 3:
        return CCIF(0);
    }
    return REFS(BIT(mode - 4));
}

enum { RISES = 1, FALLS = 2 };

/* Which edges a trigger output has now */
static uint32_t trigger_edges(const timer *t, uint32_t mode, uint32_t what, bool cen_was) {
    if (mode == 1) {
        bool on = t->cr1 & CEN;
        return on == cen_was ? 0 : on ? RISES : FALLS;
    }
    if (!(what & trigger_events(mode)))
        return 0;
    if (mode < 4)
        return RISES | FALLS; /* a pulse */
    return t->ref & BIT(mode - 4) ? RISES : FALLS;
}

static uint32_t master_mode(const timer *t) {
    return t->cr2 >> 4 & 7;
}

/* The numbers of the timers that ITR0 to ITR3 of a timer lead to */
static const uint8_t masters[TIMERS][4] = {TIMER_MASTERS};

/* TIM10, 11, 13 and 14 have no trigger output and give their output 1. */
static int tells_others(int n) {
    return traits[n].channels == 1 ? 0 : TELLS_TRGO;
}

/* Whether timer `slave` listens to timer n */
static bool follows(const chip *c, int slave, int n) {
    const timer *t = &c->tim[slave];
    uint32_t source = trigger_source(t);
    return slave_mode(t) && source < 4 && masters[slave][source] == n + 1;
}

static void timer_trigger(nh_part *p, chip *c, int n, bool high);

static void tell(nh_part *p, chip *c, int n, int which, uint32_t edges) {
    adc_hears(p, c, n, which, edges);
    dac_hears(p, c, n, which, edges);
    if (which != tells_others(n))
        return;
    for (int s = 0; s < TIMERS; s++) {
        if (!follows(c, s, n))
            continue;
        if (edges & RISES)
            timer_trigger(p, c, s, true);
        if (edges & FALLS)
            timer_trigger(p, c, s, false);
    }
}

/* Which things that a timer tells somebody listens to, as bits */
static uint32_t listeners(const chip *c, int n) {
    uint32_t to = adc_listens(c, n) | dac_listens(c, n);
    for (int s = 0; s < TIMERS; s++)
        if (follows(c, s, n))
            to |= BIT(tells_others(n));
    return to;
}

/* Something has happened to timer n: flags, requests, pads, and whoever listens. */
static void timer_note(nh_part *p, chip *c, int n, uint32_t what) {
    timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    t->flags |= what & flags_of(has);
    uint32_t requests = what & 0xff;
    if (t->cr2 & CCDS) /* 17.4.2 */
        requests = (requests & ~CCIFS) | (what & UIF ? CCIFS : 0);
    requests &= t->dier >> 8 & flags_of(has);
    for (int i = 0; requests && i < 7; i++)
        if (requests & BIT(i))
            dma_pulse(p, c, has->dma + i);

    for (uint32_t refs = what >> 25 & 15; refs; refs &= refs - 1) {
        int i = __builtin_ctz(refs);
        pad_out(p, c, has->block, SIG_CH1 + i);
        if (i < has->complementary)
            pad_out(p, c, has->block, SIG_CH1N + i);
    }
    bool was_on = t->told_cen;
    t->told_cen = t->cr1 & CEN;
    uint8_t was = t->oc;
    t->oc = 0;
    for (int i = 0; i < has->channels; i++)
        t->oc |= (timer_level(c, n, i, false) == NH_HIGH) << i;
    uint32_t to = listeners(c, n);
    for (int which = 0; to >> which; which++) {
        uint32_t edges;
        if (!(to >> which & 1))
            continue;
        if (which < 4)
            edges = (t->oc ^ was) >> which & 1 ? (t->oc >> which & 1 ? RISES : FALLS) : 0;
        else
            edges = trigger_edges(t, master_mode(t), what, was_on);
        if (edges)
            tell(p, c, n, which, edges);
    }
}

/* Both lines of a timer that a pad may bring out, as they are now */
static void timer_pads(nh_part *p, chip *c, int n) {
    const timer_traits *has = &traits[n];
    for (int i = 0; i < has->channels; i++) {
        pad_out(p, c, has->block, SIG_CH1 + i);
        if (i < has->complementary)
            pad_out(p, c, has->block, SIG_CH1N + i);
    }
}

/* Some interrupts serve two timers. */
static void timer_irqs(nh_part *p, chip *c, int n) {
    const timer_traits *has = &traits[n];
    uint32_t on = c->tim[n].flags & c->tim[n].dier;
    const uint8_t irq[] = {has->irq_break, has->irq_update, has->irq_trigger, has->irq_compare};
    const uint32_t what[] = {on & BIF, on & UIF, on & (TIF | COMIF), on & CCIFS};
    for (int i = 0; i < 4; i++) {
        uint32_t asks = 0;
        for (int k = 0; k < 4; k++)
            if (irq[k] == irq[i])
                asks |= what[k];
        irq_share(p, c, irq[i], n, asks);
    }
}

/* The happenings somebody waits for */
static uint32_t watched(const chip *c, int n) {
    const timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    uint32_t requests = t->dier >> 8 & 0x7f, to = listeners(c, n);
    uint32_t watch = (t->dier & 0xff & ~t->flags) | requests;
    if ((t->cr2 & CCDS) && (requests & CCIFS))
        watch |= UIF;
    if (to & BIT(TELLS_TRGO))
        watch |= trigger_events(master_mode(t));
    bool off = advanced(has) && !(t->bdtr & MOE), comes_back = (t->bdtr & AOE) && !t->breaking;
    for (int i = 0; i < has->channels; i++) {
        bool seen = (to >> i & 1) || pad_connected(c, has->block, SIG_CH1 + i) ||
                    (i < has->complementary && pad_connected(c, has->block, SIG_CH1N + i));
        if (!seen || !(channel_enable(t, i) & (CCE | CCNE)) || is_input(t, i))
            continue;
        if (!off)
            watch |= REFS(BIT(i));
        else if (comes_back)
            watch |= UIF;
    }
    return watch & ~ANEW & (flags_of(has) | REFS(15));
}

/* When the next event that is watched takes place. It tries on a copy, for as long as it takes until
 * everything repeats. */
static uint64_t next_watched(const chip *c, int n) {
    uint32_t watch = watched(c, n);
    if (!watch || !runs(&c->tim[n]))
        return NEVER;
    timer t = c->tim[n];
    for (uint32_t turns = 0; turns < 3 * (t.repeat + 1) + t.repeat_left && runs(&t);) {
        uint64_t counts = counts_to_event(&t);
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

static void timer_plan(nh_part *p, chip *c, int n) {
    const timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    uint64_t when = next_watched(c, n);
    for (int i = 0; i < has->complementary; i++)
        if ((channel_enable(t, i) & (CCE | CCNE)) == (CCE | CCNE) && (t->bdtr & MOE))
            when = later_than(c->cycle, t->turned[i] + dead_time(t), when);
    if (advanced(has) && !(t->bdtr & MOE) && (t->bdtr & OSSI))
        when = later_than(c->cycle, t->broke + dead_time(t), when);
    for (int i = 0; i < INPUTS; i++)
        if (t->settles[i] < when)
            when = t->settles[i];
    wait_cycle(c, WAIT_TIM + n, when);
    timer_irqs(p, c, n);
}

/* ------------------------------------------------------------ time passes */

/* Leaves out whole rounds, all like the last one, which has ended at `at`. */
static void skip_rounds(timer *t, uint64_t at, uint64_t now) {
    uint64_t round = round_of(t), skipped = (now - at) / round * round;
    t->base += skipped;
    for (int i = 0; i < 4; i++)
        if (t->turned[i] + round > at)
            t->turned[i] += skipped;
}

/* Takes the state to now. Long spans in which nothing new happens are left out once they repeat. */
static void timer_sync(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    uint64_t loaded = NEVER;
    while (runs(t)) {
        uint64_t counts = counts_to_event(t), at = time_of_count(t, counts);
        if (at > c->cycle) {
            uint64_t clocks = c->cycle - t->base + t->tick, pace = (uint64_t)(t->psc_now + 1) * t->divider;
            uint32_t passed = (uint32_t)(clocks / pace);
            t->cnt = t->down ? t->cnt - passed : t->cnt + passed;
            t->tick = (uint32_t)(clocks % pace);
            break;
        }
        uint32_t what = next_event(t, counts, at);
        timer_note(p, c, n, what);
        if (!(what & UIF) && !((what & TURNED) && (t->cr1 & UDIS)))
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

static void input_settles(nh_part *p, chip *c, int n, int input);

static void timer_due(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    timer_sync(p, c, n);
    /* An output that has waited for its dead time, or for its idle level */
    if (advanced(&traits[n])) {
        timer_pads(p, c, n);
        timer_note(p, c, n, 0);
    }
    for (int i = 0; i < INPUTS; i++)
        if (t->settles[i] <= c->cycle)
            input_settles(p, c, n, i);
    timer_plan(p, c, n);
}

/* ----------------------------------------------------------------- inputs */

/* 17.4.3, ETF, 17.4.7, ICxF: cycles for which a new level has to last */
static uint64_t filter_time(const timer *t, uint32_t code) {
    static const uint8_t samples[] = {0, 2, 4, 8, 6, 8, 6, 8, 6, 8, 5, 6, 8, 5, 6, 8};
    static const uint8_t spacing[] = {0, 1, 1, 1, 2, 2, 4, 4, 8, 8, 16, 16, 16, 32, 32, 32};
    uint32_t unit = code < 4 ? 1 : 1u << (t->cr1 >> 8 & 3);
    return (uint64_t)samples[code] * spacing[code] * unit * t->divider;
}

/* 17.4.9: the bits of CCER that say which edges an input takes. Where a timer knows both, both edges count. */
#define EDGE_BITS (TIMER_BOTH_EDGES ? CCP | CCNP : CCP)
static bool edge_counts(uint32_t enable, bool high) {
    return (enable & EDGE_BITS) == (CCP | CCNP) || high != ((enable & CCP) != 0);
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
    for (int i = 0; i < traits[n].channels; i++) {
        uint32_t from = channel_mode(t, i) & CC_SELECT, enable = channel_enable(t, i);
        if (!(enable & CCE) || !((from == 1 && input == i) || (from == 2 && input == (i ^ 1))))
            continue;
        if (!edge_counts(enable, high))
            continue;
        uint32_t every = 1u << (channel_mode(t, i) >> 2 & 3);
        if (++t->captured[i] < every)
            continue;
        t->captured[i] = 0;
        capture(p, c, n, i);
    }
}

/* UG, and what a trigger does in reset mode: 17.4.6 */
static void restart(nh_part *p, chip *c, int n, bool by_software) {
    timer *t = &c->tim[n];
    uint32_t cen = t->cr1 & CEN, what = update(t);
    if (by_software)
        t->cr1 |= cen; /* OPM stops the counter when it turns over. */
    if (centred(t))
        t->down = false;
    t->cnt = t->down ? t->arr_now : 0;
    t->tick = 0;
    if (t->cr1 & URS)
        what &= ~UIF;
    timer_note(p, c, n, what | ANEW | refer(t, 0));
}

static void commutate(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    memcpy(t->ccmr_now, t->ccmr, sizeof t->ccmr_now);
    t->ccer_now = t->ccer;
    timer_note(p, c, n, COMIF);
}

/* An edge of the trigger input, TRGI */
static void timer_trigger(nh_part *p, chip *c, int n, bool high) {
    timer *t = &c->tim[n];
    uint32_t mode = slave_mode(t);
    if (!t->clocked)
        return;
    timer_sync(p, c, n);
    t->trigger = high;
    if (mode && (high || mode == GATED)) {
        timer_note(p, c, n, TIF);
        if ((t->cr2 & (CCPC | CCUS)) == (CCPC | CCUS) && high && traits[n].complementary)
            commutate(p, c, n);
        if (mode == RESTART)
            restart(p, c, n, false);
        if (mode == START) {
            t->cr1 |= CEN;
            timer_note(p, c, n, 0);
        } else if (mode == EXTERNAL && !(t->smcr & ECE)) {
            timer_note(p, c, n, count_edge(t, c->cycle));
        }
    }
    timer_plan(p, c, n);
}

/* 17.3.16, table 94; both inputs after their polarity */
static void encoder(nh_part *p, chip *c, int n, int input) {
    timer *t = &c->tim[n];
    uint32_t mode = slave_mode(t);
    if (input > 1 || !(mode & (input ? ENCODER_TI2 : ENCODER_TI1)) || mode > ENCODER_BOTH)
        return;
    bool one = ((t->input & BIT(0)) != 0) != ((t->ccer & CCP) != 0);
    bool two = ((t->input & BIT(1)) != 0) != ((t->ccer & CCP << 4) != 0);
    t->down = input ? one != two : one == two;
    timer_note(p, c, n, count_edge(t, c->cycle));
}

/* The level that lets the counter run in gated mode */
static bool trigger_level(const chip *c, int n) {
    const timer *t = &c->tim[n];
    uint32_t source = trigger_source(t);
    if (source == FROM_ETR)
        return ((t->input & BIT(INPUT_ETR)) != 0) != ((t->smcr & ETP) != 0);
    if (source == TI1_LEVEL || source == TI2_LEVEL) {
        int input = source == TI2_LEVEL;
        return ((t->input & BIT(input)) != 0) != ((t->ccer >> 4 * input & EDGE_BITS) == CCP);
    }
    for (int m = 0; m < TIMERS; m++) {
        if (!follows(c, n, m))
            continue;
        const timer *master = &c->tim[m];
        uint32_t mode = master_mode(master);
        if (tells_others(m) == 0)
            return master->oc & 1;
        return mode == 1 ? master->cr1 & CEN : mode >= 4 && (master->ref >> (mode - 4) & 1);
    }
    return false;
}

/* 17.4.3, TS: which input is the trigger */
static void slave(nh_part *p, chip *c, int n, int input, bool high) {
    const timer *t = &c->tim[n];
    uint32_t source = trigger_source(t), enable = t->ccer >> 4 * input & 15;
    if (source == TI1_EDGES && input == 0) {
        timer_trigger(p, c, n, true);
        c->tim[n].trigger = false;
    } else if ((source == TI1_LEVEL && input == 0) || (source == TI2_LEVEL && input == 1)) {
        if ((enable & EDGE_BITS) == (CCP | CCNP) && slave_mode(t) != GATED)
            timer_trigger(p, c, n, true);
        else
            timer_trigger(p, c, n, edge_counts(enable & CCP, high));
    }
}

static void external_edge(nh_part *p, chip *c, int n, bool high) {
    timer *t = &c->tim[n];
    bool active = high != ((t->smcr & ETP) != 0);
    uint32_t every = 1u << (t->smcr >> 12 & 3);
    if (active && ++t->divided < every)
        return;
    if (active)
        t->divided = 0;
    if ((t->smcr & ECE) && active)
        timer_note(p, c, n, count_edge(t, c->cycle));
    if (trigger_source(t) == FROM_ETR)
        timer_trigger(p, c, n, active);
}

/* 17.3.12: the outputs go off at once, whatever the core does. */
static void stop_outputs(nh_part *p, chip *c, int n, uint32_t flag) {
    timer *t = &c->tim[n];
    if (t->bdtr & MOE)
        t->broke = c->cycle;
    t->bdtr &= ~MOE;
    timer_pads(p, c, n);
    timer_note(p, c, n, flag);
}

/* The break input acts by its level. A pin that no pad brings reads low; the manual does not say. */
static void timer_breaks(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    if (!advanced(&traits[n]) || !t->clocked)
        return;
    bool pin = t->input & BIT(INPUT_BREAK), was = t->breaking;
    t->breaking = (t->bdtr & BKE) && pin == ((t->bdtr & BKP) != 0);
    if (t->breaking && !was)
        stop_outputs(p, c, n, BIF);
}

/* RM 17.4.18: BKE lets the clock security system through, too, whatever the pin does. */
static void timers_lose_clock(nh_part *p, chip *c) {
    for (int n = 0; n < TIMERS; n++)
        if (advanced(&traits[n]) && c->tim[n].clocked && (c->tim[n].bdtr & BKE)) {
            timer_sync(p, c, n);
            stop_outputs(p, c, n, BIF);
        }
}

/* A level has passed the filter of its input. The state is that of now. */
static void input_settles(nh_part *p, chip *c, int n, int input) {
    timer *t = &c->tim[n];
    t->settles[input] = NEVER;
    t->input ^= BIT(input);
    bool high = t->input & BIT(input);
    if (input == INPUT_BREAK) {
        timer_breaks(p, c, n);
    } else if (input == INPUT_ETR) {
        external_edge(p, c, n, high);
    } else {
        encoder(p, c, n, input);
        captures(p, c, n, input, high);
        slave(p, c, n, input, high);
    }
}

/* A new level at an input, before the filter */
static void timer_input(nh_part *p, chip *c, int n, int input, bool high) {
    timer *t = &c->tim[n];
    if (high == ((t->raw & BIT(input)) != 0))
        return;
    t->raw ^= BIT(input);
    if (!t->clocked)
        return;
    /* 17.4.2, TI1S: the first three inputs, combined by exclusive or */
    if ((t->cr2 & TI1S) && input < 3) {
        high = __builtin_parity(t->raw & 7);
        input = 0;
    }
    timer_sync(p, c, n);
    uint32_t code = 0;
    if (input == INPUT_ETR)
        code = t->smcr >> 8 & 15;
    else if (input < INPUT_ETR && is_input(t, input))
        code = channel_mode(t, input) >> 4 & 15;
    if (high == ((t->input & BIT(input)) != 0))
        t->settles[input] = NEVER;
    else if (code)
        t->settles[input] = c->cycle + filter_time(t, code);
    else
        input_settles(p, c, n, input);
    timer_plan(p, c, n);
}

/* A pad has another level, or brings a signal to the timer or away from it. */
static void timer_in(nh_part *p, chip *c, int n, int signal, bool high) {
    int input = signal <= SIG_CH4 ? signal : signal == SIG_ETR ? INPUT_ETR : signal == SIG_BKIN ? INPUT_BREAK : -1;
    if (input >= 0 && (input < traits[n].channels || input >= INPUT_ETR))
        timer_input(p, c, n, input, high);
    if (signal <= SIG_CH3N && c->tim[n].clocked) {
        timer_sync(p, c, n);
        timer_plan(p, c, n);
    }
}

/* -------------------------------------------------------------- registers */

static uint32_t input_levels(const chip *c, int n) {
    static const uint8_t signals[INPUTS] = {SIG_CH1, SIG_CH2, SIG_CH3, SIG_CH4, SIG_ETR, SIG_BKIN};
    uint32_t levels = 0;
    for (int i = 0; i < INPUTS; i++)
        levels |= (uint32_t)pad_seen(c, traits[n].block, signals[i]) << i;
    return levels;
}

static void timer_reset(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    uint8_t levels = (uint8_t)input_levels(c, n);
    *t = (timer){.base = c->cycle, .raw = levels, .input = levels};
    t->clocked = block_on(c, traits[n].block);
    t->divider = timer_cycles(c, traits[n].block);
    t->top = traits[n].wide ? 0xffffffff : 0xffff;
    t->arr = t->arr_now = t->top;
    for (int i = 0; i < INPUTS; i++)
        t->settles[i] = NEVER;
    timer_pads(p, c, n);
    timer_plan(p, c, n);
}

static void timer_clock(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    bool on = block_on(c, traits[n].block);
    uint32_t divider = timer_cycles(c, traits[n].block);
    if ((on == t->clocked && divider == t->divider) || !t->divider)
        return;
    timer_sync(p, c, n);
    t->clocked = on;
    t->tick = t->tick / t->divider * divider;
    t->divider = divider;
    if (on) {
        /* What the pads have done in the meantime comes as if it happened now. */
        uint8_t levels = (uint8_t)input_levels(c, n);
        for (int i = 0; i < INPUTS; i++)
            timer_input(p, c, n, i, levels >> i & 1);
    }
    timer_pads(p, c, n);
    timer_plan(p, c, n);
}

/* The cycle after `counts` counts, if the clock drives the counter */
static uint64_t count_at(const timer *t, uint64_t counts) {
    return runs(t) ? time_of_count(t, counts) : NEVER;
}

/* Which registers a timer has */
static bool timer_has(const timer_traits *has, uint32_t reg) {
    if (reg >= TIM_CCR1 && reg <= TIM_CCR4)
        return (reg - TIM_CCR1) / 4 < has->channels;
    switch (reg) {
    case TIM_CR1:
    case TIM_DIER:
    case TIM_SR:
    case TIM_EGR:
    case TIM_CNT:
    case TIM_PSC:
    case TIM_ARR:
        return true;
    case TIM_CR2:
        return has->centred || !has->channels; /* chapter 19: not TIM9 to TIM14 */
    case TIM_SMCR:
        return has->slave;
    case TIM_CCMR1:
    case TIM_CCER:
        return has->channels;
    case TIM_CCMR2:
    case TIM_DCR:
    case TIM_DMAR:
        return has->channels > 2;
    case TIM_RCR:
    case TIM_BDTR:
        return advanced(has);
    case TIM_OR:
        return TIMER_HAS_OR(has->block);
    }
    return false;
}

static uint32_t timer_word(const timer *t, uint32_t reg) {
    switch (reg) {
    case TIM_CR1:
        return (t->cr1 & ~DIR) | (t->down ? DIR : 0);
    case TIM_CR2:
        return t->cr2;
    case TIM_DCR:
        return t->dcr;
    case TIM_SMCR:
        return t->smcr;
    case TIM_DIER:
        return t->dier;
    case TIM_SR:
        return t->flags;
    case TIM_CCMR1:
        return t->ccmr[0];
    case TIM_CCMR2:
        return t->ccmr[1];
    case TIM_CCER:
        return t->ccer;
    case TIM_CNT:
        return t->cnt;
    case TIM_PSC:
        return t->psc;
    case TIM_ARR:
        return t->arr;
    case TIM_RCR:
        return t->repeat;
    case TIM_BDTR:
        return t->bdtr;
    }
    return reg >= TIM_CCR1 && reg <= TIM_CCR4 ? t->ccr[(reg - TIM_CCR1) / 4] : 0;
}

static uint32_t timer_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    timer *t = &c->tim[n];
    uint32_t word = reg & ~3u;
    if (!timer_has(&traits[n], word)) {
        /* ST's library looks at SMCR of every timer whose TRGO it sets, and writes it only where there is one; and at
         * CCER of every timer that it switches off. */
        if (word != TIM_SMCR && word != TIM_CCER)
            no_register(p, traits[n].name, reg);
        return 0;
    }
    bool calm = count_at(t, counts_to_event(t)) > c->cycle; /* nothing happens in timer_sync() */
    timer_sync(p, c, n);
    timer_plan(p, c, n);
    if (word == TIM_DMAR && (t->dcr || t->cr1)) /* 17.4.20: without a setting it shows CR1 */
        refuse(p, "a burst of a timer's DMA requests (TIMx_DMAR)");
    bool capture_read = word >= TIM_CCR1 && word <= TIM_CCR4 && is_input(t, (int)(word - TIM_CCR1) / 4);
    if (calm && !capture_read)
        stays(p, c, count_at(t, word == TIM_CNT ? 1 : counts_to_event(t)));
    if (capture_read) {
        t->flags &= ~CCIF((int)(word - TIM_CCR1) / 4); /* 17.4.5, CC1IF */
        timer_irqs(p, c, n);
    }
    return timer_word(t, word) >> 8 * (reg & 3) & lanes(bytes);
}

static void write_cr1(nh_part *p, timer *t, const timer_traits *has, uint32_t value) {
    if ((t->cr1 & CEN) && !(t->cr1 & CMS) && (value & CMS))
        nh_fault(p, "%s is switched to centre-aligned mode while it runs (RM " SECTION("17.4.1", "13.4.1") ")",
                 has->name);
    if (!has->centred)
        value &= ~(CMS | DIR);
    t->cr1 = value & (has->channels ? 0x3ff : 0x8f);
    uint32_t mode = slave_mode(t);
    if (!(value & CMS) && !(mode >= ENCODER_TI1 && mode <= ENCODER_BOTH))
        t->down = value & DIR;
    if (!(value & ARPE))
        t->arr_now = t->arr;
}

static void write_cr2(nh_part *p, timer *t, const timer_traits *has, uint32_t value) {
    if (((value ^ t->cr2) & 0x7f00) && (t->bdtr >> 8 & 3))
        nh_fault(p, "the idle levels in %s_CR2 are locked (RM " SECTION("17.4.2", "13.4.2") ")", has->name);
    t->cr2 = value & (advanced(has) ? 0x7ffd : has->channels ? 0xf8 : 0x70);
}

static void write_smcr(nh_part *p, chip *c, int n, uint32_t value) {
    timer *t = &c->tim[n];
    timer next = {.smcr = value & (traits[n].centred ? 0xfff7 : 0xf7)};
    uint32_t mode = slave_mode(&next), source = trigger_source(&next);
    if (!traits[n].centred && ((mode >= ENCODER_TI1 && mode <= ENCODER_BOTH) || source == FROM_ETR))
        nh_fault(p, "%s has neither an encoder mode nor an external trigger (RM " SECTION("19.4.2", "14.4.3") ")",
                 traits[n].name);
    if (slave_mode(t) && mode && source != trigger_source(t))
        nh_fault(p, "TS in %s_SMCR changes while a slave mode is selected (RM " SECTION("17.4.3", "13.4.3") ")",
                 traits[n].name);
    t->smcr = next.smcr;
    /* The master may have run on without anybody who listened. */
    for (int m = 0; m < TIMERS; m++) {
        if (!follows(c, n, m) || !c->tim[m].clocked)
            continue;
        timer_sync(p, c, m);
        timer_plan(p, c, m);
    }
}

/* 17.4.7: OCxFE lets a trigger act on an output sooner. It says nothing where no trigger is chosen. */
static void quick_outputs(nh_part *p, const timer *t) {
    if (!(t->smcr & 0x77))
        return;
    for (int i = 0; i < 4; i++) {
        uint32_t mode = t->ccmr[i / 2] >> 8 * (i & 1);
        if (!(mode & CC_SELECT) && mode & OCFE)
            refuse(p, "an output that a trigger speeds up (OCxFE in TIMx_CCMRx)");
    }
}

static void write_ccmr(nh_part *p, timer *t, int half, uint32_t value) {
    uint32_t old = t->ccmr[half];
    t->ccmr[half] = value;
    for (int k = 0; k < 2; k++) {
        int i = 2 * half + k;
        uint32_t now = value >> 8 * k, before = old >> 8 * k;
        if (((now ^ before) & CC_SELECT) && (t->ccer >> 4 * i & CCE))
            nh_fault(p, "CC%dS in TIMx_CCMRx changes while the channel is on (RM " SECTION("17.4.7", "13.4.7") ")",
                     i + 1);
        if ((now & CC_SELECT) == CC_SELECT)
            refuse(p, "TRC as input of a capture channel (CCxS = 11b)");
        if (now & CC_SELECT)
            continue;
        if (now & OCCE)
            refuse(p, "OCxCE in TIMx_CCMRx");
        if (!(now & OCPE))
            t->ccr_now[i] = t->ccr[i] & t->top;
    }
    quick_outputs(p, t);
    uint32_t kept = t->cr2 & CCPC ? OC_MODES : 0;
    t->ccmr_now[half] = (value & ~kept) | (t->ccmr_now[half] & kept);
}

static void write_ccer(nh_part *p, timer *t, const timer_traits *has, uint32_t value) {
    uint32_t mask = 0;
    for (int i = 0; i < has->channels; i++)
        mask |= (i < has->complementary ? 15u : CCE | EDGE_BITS) << 4 * i;
    if (((value ^ t->ccer) & 0xaaaa) && (t->bdtr >> 8 & 3) >= 2)
        nh_fault(p, "the polarities in %s_CCER are locked (RM " SECTION("17.4.9", "13.4.9") ")", has->name);
    t->ccer = value & mask;
    t->ccer_now = t->cr2 & CCPC ? (t->ccer & ~OC_ENABLES) | (t->ccer_now & OC_ENABLES) : t->ccer;
    for (int i = 0; i < 4; i++)
        if (!(value >> 4 * i & CCE))
            t->captured[i] = 0; /* 17.4.7, IC1PSC */
}

/* 17.4.18: LOCK is written once, and closes more and more bits. */
static void write_bdtr(nh_part *p, chip *c, int n, uint32_t value) {
    timer *t = &c->tim[n];
    uint32_t lock = t->bdtr >> 8 & 3, fixed = 0;
    value &= 0xffff;
    if (lock)
        fixed |= 3 << 8;
    if (lock >= 1)
        fixed |= 0xff | BKE | BKP | AOE;
    if (lock >= 2)
        fixed |= OSSR | OSSI;
    if ((value ^ t->bdtr) & fixed & ~(3u << 8))
        nh_fault(p, "%s_BDTR is locked at level %u and keeps some bits (RM " SECTION("17.4.18", "13.4.18") ")",
                 traits[n].name, (unsigned)lock);
    bool was_on = t->bdtr & MOE;
    t->bdtr = (value & ~fixed) | (t->bdtr & fixed);
    if (was_on && !(t->bdtr & MOE))
        t->broke = c->cycle;
    timer_breaks(p, c, n);
    if (t->breaking)
        t->bdtr &= ~MOE;
}

static void timer_generate(nh_part *p, chip *c, int n, uint32_t value) {
    timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    for (int i = 0; i < has->channels; i++) {
        if (!(value & CCIF(i)))
            continue;
        if (is_input(t, i))
            capture(p, c, n, i);
        else
            timer_note(p, c, n, CCIF(i));
    }
    if ((value & TIF) && has->slave)
        timer_note(p, c, n, TIF);
    if ((value & COMIF) && has->complementary)
        commutate(p, c, n);
    if ((value & BIF) && advanced(has))
        stop_outputs(p, c, n, BIF);
    if (value & UIF)
        restart(p, c, n, true);
}

static void write_compare(timer *t, int channel, uint32_t value) {
    if (is_input(t, channel))
        return; /* 17.4.14: read-only then */
    t->ccr[channel] = value & t->top;
    if (!(channel_mode(t, channel) & OCPE))
        t->ccr_now[channel] = value & t->top;
}

static void timer_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    uint32_t word = reg & ~3u;
    if (!timer_has(has, word)) {
        no_register(p, has->name, reg);
        return;
    }
    timer_sync(p, c, n);
    /* The flags are cleared by zeros and set by nothing, the bits of EGR do something once. */
    uint32_t rest = word == TIM_SR ? ~0u : word == TIM_CNT ? t->cnt : timer_word(t, word);
    value = merged(rest, value, reg & 3, bytes);
    switch (word) {
    case TIM_CR1:
        write_cr1(p, t, has, value);
        break;
    case TIM_CR2:
        write_cr2(p, t, has, value);
        break;
    case TIM_SMCR:
        write_smcr(p, c, n, value);
        quick_outputs(p, t);
        t->trigger = trigger_level(c, n);
        break;
    case TIM_DIER:
        t->dier = value & (flags_of(has) & 0xff) * (has->dma ? 0x101 : 1) & 0x7fff;
        for (int i = 0; has->dma && i < 7; i++)
            if (!(t->dier >> (8 + i) & 1))
                dma_forget(c, has->dma + i);
        break;
    case TIM_SR:
        t->flags &= value;
        if (t->breaking)
            t->flags |= BIF;
        break;
    case TIM_EGR:
        timer_generate(p, c, n, value);
        break;
    case TIM_CCMR1:
    case TIM_CCMR2:
        write_ccmr(p, t, word == TIM_CCMR2, value);
        break;
    case TIM_CCER:
        write_ccer(p, t, has, value);
        t->trigger = trigger_level(c, n);
        break;
    case TIM_CNT:
        t->cnt = value & t->top;
        break;
    case TIM_PSC:
        t->psc = value & 0xffff;
        break;
    case TIM_ARR:
        t->arr = value & t->top;
        if (!(t->cr1 & ARPE))
            t->arr_now = t->arr;
        break;
    case TIM_RCR:
        t->repeat = value & 0xff;
        break;
    case TIM_BDTR:
        write_bdtr(p, c, n, value);
        break;
    case TIM_OR: /* 18.4.19, 18.4.20 and 19.5.11 */
        if (TIMER_OR_REFUSED(has->block, value))
            refuse(p, "another source of a trigger or an input of a timer (TIMx_OR)");
        break;
    case TIM_DCR: /* 17.4.19: what it says counts once somebody uses TIMx_DMAR */
        t->dcr = value & 0x1f1f;
        break;
    case TIM_DMAR:
        refuse(p, "a burst of a timer's DMA requests (TIMx_DMAR)");
        break;
    default:
        write_compare(t, (int)(word - TIM_CCR1) / 4, value);
    }
    timer_note(p, c, n, refer(t, 0));
    timer_pads(p, c, n);
    timer_plan(p, c, n);
}

static const block_kind timer_kind = {
    .read = timer_read,
    .write = timer_write,
    .reset = timer_reset,
    .clock = timer_clock,
    .out = timer_out,
    .in = timer_in,
};
