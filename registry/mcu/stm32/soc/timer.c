/* timer.c - the timers: advanced (TIM1, TIM8; RM chapter 29), general-purpose (TIM2 to TIM4, chapter
 * 30; TIM15 to TIM17, chapter 31) and basic (TIM6, TIM7, chapter 32). They differ in what they have,
 * see TIMER_LIST of the chip; citations are of chapter 29 unless they say otherwise.
 *
 * The counter is not stepped. The state holds for the cycle `base` of HCLK, and timer_sync() takes it
 * forward to now from event to event: the counter turns over, or meets a compare register. An alarm
 * is set for the next event that somebody can notice, so an output that stands still costs nothing.
 *
 * Not published and not modelled: the counter starts one clock after CEN is set (29.3.3), and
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
#ifdef CHIP_IS_G0
    /* RM0444 21.4.30, 22.4.27, 23.4.14 and 25.6.21 */
    TIM_DCR = 0x48,
    TIM_DMAR = 0x4c,
    TIM_OR1 = 0x50,
    TIM_CCMR3 = 0x54,
    TIM_CCR5 = 0x58,
    TIM_CCR6 = 0x5c,
    TIM_AF1 = 0x60,
    TIM_AF2 = 0x64,
    TIM_TISEL = 0x68,
    TIM_DTR2 = 0x400, /* behind the end of the block: not in this family, and so is the next */
    TIM_ECR = 0x404,
#else
    TIM_CCR5 = 0x48,
    TIM_CCR6 = 0x4c,
    TIM_CCMR3 = 0x50,
    TIM_DTR2 = 0x54,
    TIM_ECR = 0x58,
    TIM_TISEL = 0x5c,
    TIM_AF1 = 0x60,
    TIM_AF2 = 0x64,
    TIM_OR1 = 0x68,
    TIM_DCR = 0x3dc,
    TIM_DMAR = 0x3e0,
#endif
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
#define UIFREMAP BIT(11)
#define DITHEN BIT(12)
/* CR2 */
#define CCPC BIT(0)
#define CCUS BIT(2)
#define CCDS BIT(3)
#define TI1S BIT(7)
/* SMCR */
#define ECE BIT(14)
#define ETP BIT(15)
enum { INTERNAL, ENCODER_TI1, ENCODER_TI2, ENCODER_BOTH, RESTART, GATED, START, EXTERNAL, RESTART_START };
enum { TI1_EDGES = 4, TI1_LEVEL, TI2_LEVEL, FROM_ETR }; /* TS; the others are timers */
/* SR, and the enables of the interrupts in DIER; those of the DMA requests are 8 bits higher. */
#define UIF BIT(0)
#define CCIF(channel) ((channel) < 4 ? BIT(1 + (channel)) : BIT(12 + (channel)))
#define CCIFS 0x1eu
#define COMIF BIT(5)
#define TIF BIT(6)
#define BIF BIT(7)
#define SBIF BIT(13)
#define B2IF BIT(8)
#define CCOF(channel) BIT(9 + (channel))
#define FLAGS 0x0003ffffu
/* Other things that happen */
#define TURNED BIT(24)                    /* the counter has turned over */
#define REFS(channels) ((channels) << 25) /* OCxREFC has changed, for six channels */
#define ANEW BIT(31)                      /* UG or a trigger has put the counter to its start */
/* CCMR, for each channel; bit 8 is the fourth bit of OCxM */
#define CC_SELECT 3u
#define OCFE BIT(2)
#define OCPE BIT(3)
#define OCCE BIT(7)
/* The bits of OCxM that CCPC covers, those of a channel with a complementary output */
#define OC_MODES 0x01017070u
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
#define BK2E BIT(24)
#define BK2P BIT(25)
/* DTR2 */
#define DTAE BIT(16)
/* CCR5 */
#define GC5C(channel) BIT(29 + (channel))

enum { INPUT_ETR = 4, INPUT_BREAK, INPUT_BREAK2 }; /* behind the four channels */

/* What a timer has */
typedef struct timer_traits {
    uint8_t block, channels, complementary, breaks, repeat_bits;
    bool wide, centred, slave;
    uint8_t irq_break, irq_update, irq_trigger, irq_compare;
    uint8_t dma_channels, dma_update, dma_trigger, dma_commutation; /* requests, 0 for none */
    const char *name;
} timer_traits;
#define TRAITS(name, channels, complementary, breaks, bits, wide, centred, slave, bi, ui, ti, ci, cd, ud, td, md)      \
    {B_##name, channels, complementary, breaks, bits, wide, centred, slave, IRQ_##bi,                                  \
     IRQ_##ui, IRQ_##ti, IRQ_##ci,      cd,     ud,   td,   md,      #name},
static const timer_traits traits[TIMERS] = {TIMER_LIST(TRAITS)};

static uint32_t channel_mode(const timer *t, int channel) {
    uint32_t r = t->ccmr_now[channel >> 1] >> 8 * (channel & 1);
    return (r & 0xff) | (r >> 8 & 0x100);
}

/* OCxM */
static uint32_t compare_mode(const timer *t, int channel) {
    uint32_t mode = channel_mode(t, channel);
    return (mode >> 4 & 7) | (mode >> 5 & 8);
}

static uint32_t channel_enable(const timer *t, int channel) {
    return t->ccer_now >> 4 * channel & 15;
}

static bool is_input(const timer *t, int channel) {
    return channel_mode(t, channel) & CC_SELECT;
}

static uint32_t slave_mode(const timer *t) {
    return (t->smcr & 7) | (t->smcr >> 13 & 8);
}

/* TS */
static uint32_t trigger_source(const timer *t) {
    return (t->smcr >> 4 & 7) | (t->smcr >> 17 & 0x18);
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
    for (int i = 0; i < 6; i++) {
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
    for (int i = 0; i < 6; i++) {
        uint32_t bit = BIT(i), mode = compare_mode(t, i);
        if (is_input(t, i))
            continue;
        /* 29.6.8: "In upcounting, channel 1 is active as long as TIMx_CNT<TIMx_CCR1 else inactive. In
         * downcounting, channel 1 is inactive as long as TIMx_CNT>TIMx_CCR1 else active" */
        bool pwm1 = t->down ? t->cnt <= t->ccr_now[i] : t->cnt < t->ccr_now[i];
        if (mode >= 12)
            mode = 6 + (mode & 1); /* combined and asymmetric: the same as PWM mode 1 and 2 so far */
        if (mode == 4 || (mode == 2 && (met & bit)) || (mode == 6 && !pwm1) || (mode == 7 && pwm1))
            ref &= ~bit;
        else if (mode == 5 || (mode == 1 && (met & bit)) || mode == 6 || mode == 7)
            ref |= bit;
        else if (mode == 3)
            ref ^= met & bit;
    }
    return (uint8_t)ref;
}

/* OCxREFC: combined PWM (29.3.15), asymmetric PWM (29.3.14) and the combination with channel 5
 * (29.3.16) */
static uint8_t combined(const timer *t) {
    uint32_t ref = t->ref, result = ref;
    for (int i = 0; i < 4; i++) {
        uint32_t mode = compare_mode(t, i), own = ref >> i & 1, other = ref >> (i ^ 1) & 1;
        if (mode < 12)
            continue;
        uint32_t on = mode == 12 ? own | other : mode == 13 ? own & other : t->down ? other : own;
        result = (result & ~BIT(i)) | on << i;
    }
    for (int i = 0; i < 3; i++)
        if ((t->ccr[4] & GC5C(i)) && !(ref & BIT(4)))
            result &= ~BIT(i);
    return (uint8_t)result;
}

/* Takes over new references and reports which have changed. */
static uint32_t refer(timer *t, uint32_t met) {
    t->ref = references(t, met);
    uint8_t refc = combined(t), changed = refc ^ t->refc;
    t->refc = refc;
    for (int i = 0; i < 4; i++)
        if (changed & BIT(i))
            t->turned[i] = t->base;
    return REFS((uint32_t)changed);
}

/* An update event, 29.3.4 */
static uint32_t update(timer *t) {
    if (t->cr1 & UDIS)
        return 0;
    t->psc_now = t->psc;
    t->arr_now = t->arr;
    t->repeat_left = t->repeat;
    for (int i = 0; i < 6; i++)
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
    /* 29.6.5, CC1IF: with a compare value above the reload value the flag comes with the overflow, or
     * with the underflow while counting down. */
    if (!centred(t) || !t->down)
        for (int i = 0; i < 6; i++)
            if (!is_input(t, i) && t->ccr_now[i] > top)
                what |= CCIF(i);
    if (t->repeat_left)
        t->repeat_left--;
    else
        what |= update(t);
    if (centred(t)) {
        /* 29.3.4: "if the update source is a counter overflow, the autoreload is updated before the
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
    /* 29.6.1, CMS: centred, some passes do not count. The turning points belong to both. */
    bool counts_here = !centred(t) || turns || (t->cr1 & (down ? CMS_DOWN : CMS_UP));
    for (int i = 0; i < 6; i++) {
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

/* Whether the clock of the chip drives the counter. 29.6.14: a reload value of 0 stops it. */
static bool runs(const timer *t) {
    uint32_t mode = slave_mode(t);
    if (!t->clocked || !(t->cr1 & CEN) || !t->arr_now || (t->smcr & ECE))
        return false;
    return mode == INTERNAL || mode == RESTART || mode == START || mode == RESTART_START ||
           (mode == GATED && t->trigger);
}

/* Cycles after which everything repeats, once the registers have been loaded */
static uint64_t round_of(const timer *t) {
    uint64_t counts = centred(t) ? 2 * (uint64_t)t->arr_now : (uint64_t)t->arr_now + 1;
    return 2 * counts * (t->psc_now + 1) * t->divider * (t->repeat + 1);
}

/* ---------------------------------------------------------------- outputs */

/* 29.6.20, DTG, in cycles; the falling edge of the reference may have its own (29.6.24) */
static uint64_t dead_time(const timer *t, bool falling) {
    uint32_t g = (falling && (t->dtr2 & DTAE) ? t->dtr2 : t->bdtr) & 0xff;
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

/* The outputs while MOE is clear, table 282: at first inactive, after the dead time at their idle
 * levels. 29.3.18: the second break leaves them inactive. */
static nh_out idle_out(const timer *t, uint64_t cycle, int channel, bool second, bool inactive) {
    if (!(t->bdtr & OSSI) || !(channel_enable(t, channel) & (CCE | CCNE)))
        return NH_Z;
    uint32_t idle = t->cr2 >> (8 + 2 * channel) & 3, polarity = channel_enable(t, channel);
    if (cycle < t->broke + dead_time(t, false) || t->breaking == 2)
        return level(inactive);
    /* They never go to their active levels together. */
    bool both = (idle & 1) != ((polarity & CCP) != 0) && (idle >> 1) != ((polarity & CCNP) != 0);
    return level(both ? inactive : idle >> second & 1);
}

/* What OCx, or OCxN if `second`, does: 29.3.17 and table 282 */
static nh_out timer_level(const chip *c, int n, int channel, bool second) {
    const timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    uint32_t enable = channel_enable(t, channel);
    uint32_t own = enable & (second ? CCNE : CCE), other = enable & (second ? CCE : CCNE);
    bool inactive = enable & (second ? CCNP : CCP), ref = t->refc & BIT(channel);
    if (is_input(t, channel) || !t->clocked)
        return NH_Z;
    if (!has->breaks)
        return own ? level(ref != inactive) : NH_Z;
    if (!(t->bdtr & MOE))
        return idle_out(t, c->cycle, channel, second, inactive);
    if (!own)
        return other && (t->bdtr & OSSR) ? level(inactive) : NH_Z;
    if (!other || channel >= has->complementary)
        return level(ref != inactive);
    bool on = ref != second && c->cycle >= t->turned[channel] + dead_time(t, second);
    return level(on != inactive);
}

static nh_out timer_out(chip *c, int n, int signal) {
    if (signal <= SIG_CH4)
        return signal < traits[n].channels ? timer_level(c, n, signal, false) : NH_Z;
    if (signal <= SIG_CH4N)
        return signal - SIG_CH1N < traits[n].complementary ? timer_level(c, n, signal - SIG_CH1N, true) : NH_Z;
    return NH_Z;
}

/* ------------------------------------------- what others get to know of it */

/* Names of what a timer tells: OC1 to OC4, then */
enum { TELLS_TRGO = 4, TELLS_TRGO2, TELLS };

/* A trigger output shows either a level or only that something has happened; 29.6.2, MMS and MMS2. */
static uint32_t trigger_events(uint32_t mode, bool second) {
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
    if (mode < 8)
        return REFS(BIT(mode - 4));
    if (!second)
        return 0;
    static const uint8_t of[] = {16, 32, 8, 32, 8 | 32, 8 | 32, 16 | 32, 16 | 32};
    return REFS((uint32_t)of[mode - 8]);
}

enum { RISES = 1, FALLS = 2 };

/* Which edges a trigger output has now */
static uint32_t trigger_edges(const timer *t, uint32_t mode, bool second, uint32_t what, uint8_t cen_was) {
    uint32_t happened = what & trigger_events(mode, second), changed = what >> 25 & 63, up = changed & t->refc;
    uint32_t down = changed & ~(uint32_t)t->refc;
    if (mode == 1) {
        bool on = t->cr1 & CEN;
        return on == cen_was ? 0 : on ? RISES : FALLS;
    }
    if (!happened)
        return 0;
    if (mode < 4)
        return RISES | FALLS; /* a pulse */
    bool pulse = false;
    switch (second ? mode : 0) {
    case 10:
        return changed & 8 ? RISES | FALLS : 0;
    case 11:
        return changed & 32 ? RISES | FALLS : 0;
    case 12:
        pulse = up & (8 | 32);
        return pulse ? RISES | FALLS : 0;
    case 13:
        pulse = (up & 8) || (down & 32);
        return pulse ? RISES | FALLS : 0;
    case 14:
        pulse = up & (16 | 32);
        return pulse ? RISES | FALLS : 0;
    case 15:
        pulse = (up & 16) || (down & 32);
        return pulse ? RISES | FALLS : 0;
    }
    return up & BIT(mode - 4) ? RISES : FALLS;
}

static uint32_t master_mode(const timer *t, bool second) {
    return second ? t->cr2 >> 20 & 15 : (t->cr2 >> 4 & 7) | (t->cr2 >> 22 & 8);
}

/* A timer with one channel has no trigger output: others follow its output 1. */
static int told_to_others(int n) {
    return traits[n].channels == 1 ? 0 : TELLS_TRGO;
}

#ifdef CHIP_IS_G0
/* RM0444 tables 87, 91 and 92: the number of the input of a slave that brings another timer, or -1 */
static int trigger_input(int slave, int n) {
    int from = traits[n].block;
    switch (traits[slave].block) {
    case B_TIM1:
        return from == B_TIM2 ? 1 : from == B_TIM3 ? 2 : from == B_TIM17 ? 3 : -1;
    case B_TIM2:
        return from == B_TIM1 ? 0 : from == B_TIM3 ? 2 : from == B_TIM14 ? 3 : -1;
    case B_TIM3:
        return from == B_TIM1 ? 0 : from == B_TIM2 ? 1 : from == B_TIM14 ? 3 : -1;
    }
    return -1;
}
#else
/* Tables 267, 291 and 307: the timers that are triggers of others, by number of the input */
static int trigger_input(int slave, int n) {
    (void)slave;
    switch (traits[n].block) {
    case B_TIM1:
        return 0;
    case B_TIM2:
        return 1;
    case B_TIM3:
        return 2;
    case B_TIM4:
        return 3;
#ifdef CHIP_IS_BIG
    case B_TIM5:
        return 4;
    case B_TIM20:
        return 9;
#endif
    case B_TIM8:
        return 5;
    case B_TIM15:
        return 6;
    case B_TIM16:
        return 7;
    case B_TIM17:
        return 8;
    }
    return -1;
}
#endif

/* Whether timer `slave` listens to timer n */
static bool follows(const chip *c, int slave, int n) {
    const timer *t = &c->tim[slave];
    int input = trigger_input(slave, n);
    uint32_t source = trigger_source(t);
    return input >= 0 && slave != n && slave_mode(t) && (int)(source < 8 ? source : source - 4) == input &&
           (source < 4 || source >= 8);
}

static void timer_trigger(nh_part *p, chip *c, int n, bool high);

static void tell(nh_part *p, chip *c, int n, int which, uint32_t edges) {
    adc_hears(p, c, n, which, edges);
#ifndef CHIP_IS_G0
    dac_hears(p, c, n, which, edges);
#endif
    if (which != told_to_others(n))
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
    uint32_t to = adc_listens(c, n);
#ifndef CHIP_IS_G0
    to |= dac_listens(c, n);
#endif
    for (int s = 0; s < TIMERS; s++)
        if (follows(c, s, n))
            to |= BIT(told_to_others(n));
    return to;
}

/* DMAMUX requests of a timer by the bit of its event in SR */
static int timer_request(const timer_traits *has, int bit) {
    if (bit == 0)
        return has->dma_update;
    if (bit <= 4)
        return has->dma_channels ? has->dma_channels + bit - 1 : 0;
    return bit == 5 ? has->dma_commutation : has->dma_trigger;
}

/* ------------------------------------------------------------ pulse trains */

/* A bridge of three phases has twelve edges in each period. Where everybody at a pin can hear of its
 * pulses as a whole (nh_pulses_heard(), never in `exact`), a timer that counts up and down on its own says
 * once how wide they are, at the turn from which on it is so, and says no more until that changes.
 * The dead time only delays the edges that switch on, so a pulse is half of it later than a train
 * can say. */

static bool timer_pulses(const chip *c, int n, int signal) {
    int line = signal <= SIG_CH4 ? signal - SIG_CH1 : signal <= SIG_CH4N ? 4 + signal - SIG_CH1N : 8;
    return c->tim[n].trains >> line & 1;
}

static int line_signal(int line) {
    return line < 4 ? SIG_CH1 + line : SIG_CH1N + line - 4;
}

/* Whether everybody at the pads of a line can hear of pulses. */
static bool line_heard(nh_part *p, chip *c, int n, int line) {
    const uint8_t *pads = c->pads_of[traits[n].block][line_signal(line)];
    for (int i = 0; i < 2; i++) {
        int pad = pads[i] - 1;
        if (pad < 0)
            continue;
        if (c->port[pad >> 4].otyper >> (pad & 15) & 1)
            return false;
        if (!c->heard[pad])
            c->heard[pad] = nh_pulses_heard(p, c->pin_of[pad]) ? 2 : 1;
        if (c->heard[pad] == 1)
            return false;
    }
    return pads[0];
}

/* The trains that the registers in use make, in a copy: which lines, and what they are like. */
static void trains_of(nh_part *p, chip *c, int n, timer *to) {
    const timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    to->trains = to->middles = 0;
    to->period = to->cycle_fs = 0;
    if (!has->centred || !centred(t) || !runs(t) || slave_mode(t) != INTERNAL || t->cr1 & OPM ||
        (has->breaks && !(t->bdtr & MOE)))
        return;
    uint64_t pace = (uint64_t)(t->psc_now + 1) * t->divider;
    to->period = 2 * pace * t->arr_now;
    to->cycle_fs = c->rcc.hclk;
    for (int line = 0; line < 8; line++) {
        int i = line & 3;
        bool second = line > 3;
        if (i >= (second ? has->complementary : has->channels) || is_input(t, i))
            continue;
        uint32_t mode = compare_mode(t, i), enable = channel_enable(t, i);
        if ((mode != 6 && mode != 7) || !(enable & (second ? CCNE : CCE)) || (i < 3 && t->ccr[4] & GC5C(i)) ||
            !line_heard(p, c, n, line))
            continue;
        uint64_t on = 2 * pace * (t->ccr_now[i] < t->arr_now ? t->ccr_now[i] : t->arr_now);
        bool at_bottom = mode == 6; /* the pulse is around the count 0 */
        if (mode == 7)
            on = to->period - on;
        if (i < has->complementary && (enable & (CCE | CCNE)) == (CCE | CCNE)) {
            if (second) {
                on = to->period - on;
                at_bottom = !at_bottom;
            }
            uint64_t dead = dead_time(t, second);
            if (on < to->period)
                on = on > dead ? on - dead : 0;
        }
        if (enable & (second ? CCNP : CCP)) {
            on = to->period - on;
            at_bottom = !at_bottom;
        }
        to->trains |= (uint8_t)BIT(line);
        to->high[line] = on;
        to->middles |= (uint8_t)(at_bottom << line);
    }
}

/* How far the runtime's periods of whole picoseconds have run away from those of the chip */
static bool drifted(const timer *t, uint64_t cycle) {
    uint64_t period = (uint64_t)((double)t->period * (double)t->cycle_fs / 1000 + 0.5);
    double off = fabs((double)t->period * (double)t->cycle_fs - (double)period * 1000);
    return off * (double)((cycle - t->since) / t->period) > (double)t->cycle_fs;
}

/* The state of the timer is that of now. Ends the trains that are not right any more, and begins new ones
 * if the counter has just `turned`. */
static void trains_follow(nh_part *p, chip *c, int n, bool turned) {
    timer *t = &c->tim[n], is;
    if (!t->trains && !turned)
        return;
    trains_of(p, c, n, &is);
    bool same = is.trains == t->trains && is.middles == t->middles &&
                (!is.trains || (is.period == t->period && is.cycle_fs == t->cycle_fs));
    for (int line = 0; same && line < 8; line++)
        same = !(is.trains >> line & 1) || is.high[line] == t->high[line];
    if (same && !(turned && t->trains && drifted(t, c->cycle)))
        return;
    uint8_t was = t->trains;
    t->trains = turned ? is.trains : 0;
    t->middles = is.middles;
    t->period = is.period;
    t->cycle_fs = is.cycle_fs;
    t->since = c->cycle;
    for (int line = 0; line < 8; line++) {
        uint32_t bit = BIT(line);
        if (!((was | t->trains) & bit))
            continue;
        t->high[line] = is.trains & bit ? is.high[line] : 0;
        for (int i = 0; i < 2; i++) {
            int pad = c->pads_of[traits[n].block][line_signal(line)][i] - 1;
            if (pad < 0)
                continue;
            int pin = c->pin_of[pad];
            pad_drives(p, c, pad, pad_wants(p, c, pad));
            if (c->drive[pad] != PULSES)
                continue;
            if (was & bit) /* or the new one would wait for the end of a period of the old one */
                nh_drive(p, pin, nh_level(p, pin) ? NH_HIGH : NH_LOW);
            double hertz = 1e15 / ((double)t->period * (double)t->cycle_fs);
            double duty = (double)t->high[line] / (double)t->period;
            /* It begins at the bottom or at the top: `down` tells which way the counter goes from here. */
            if (((t->middles & bit) != 0) == !t->down)
                nh_pwm_around(p, pin, hertz, duty);
            else
                nh_pwm(p, pin, hertz, duty);
        }
    }
}

/* The pads, or where the counter stands, are not what they were when the trains began. */
static void trains_end(nh_part *p, chip *c, int n) {
    c->tim[n].period = 0;
    trains_follow(p, c, n, false);
}

static void timers_rewired(nh_part *p, chip *c) {
    for (int n = 0; n < TIMERS; n++) {
        if (!c->tim[n].trains)
            continue;
        timer_sync(p, c, n);
        trains_end(p, c, n);
        timer_plan(p, c, n);
    }
}

/* Whether trains have to be said anew at the next turn, or could begin there */
static bool trains_wait(nh_part *p, chip *c, int n) {
    const timer *t = &c->tim[n];
    timer is;
    trains_of(p, c, n, &is);
    if (is.trains & ~t->trains)
        return true;
    bool waits = t->arr != t->arr_now || t->psc != t->psc_now;
    for (int i = 0; i < traits[n].channels; i++)
        waits |= !is_input(t, i) && (t->ccr[i] & t->top) != t->ccr_now[i];
    return is.trains && waits;
}

/* Something has happened to timer n: flags, requests, pads, and whoever listens. */
static void timer_note(nh_part *p, chip *c, int n, uint32_t what) {
    timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    t->flags |= what & FLAGS;
    uint32_t requests = what & 0xff;
    if (t->cr2 & CCDS) /* 29.6.2 */
        requests = (requests & ~CCIFS) | (what & UIF ? CCIFS : 0);
    requests &= t->dier >> 8;
    for (int i = 0; requests && i < 7; i++)
        if (requests & BIT(i))
            dma_pulse(p, c, timer_request(has, i));

    trains_follow(p, c, n, what & TURNED && t->base == c->cycle);
    for (uint32_t refs = what >> 25 & 15; refs; refs &= refs - 1) {
        int i = __builtin_ctz(refs);
        pad_out(p, c, has->block, SIG_CH1 + i);
        if (i < has->complementary)
            pad_out(p, c, has->block, SIG_CH1N + i);
    }
#ifndef CHIP_IS_G0
    if ((what >> 25 & 63) & comp_blanks(c, n))
        comp_tells(p, c);
#endif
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
            edges = trigger_edges(t, master_mode(t, which == TELLS_TRGO2), which == TELLS_TRGO2, what, was_on);
        if (edges)
            tell(p, c, n, which, edges);
    }
}

/* Both lines of a timer that a pad may bring out, as they are now */
static void timer_pads(nh_part *p, chip *c, int n) {
    const timer_traits *has = &traits[n];
    trains_follow(p, c, n, false);
    for (int i = 0; i < has->channels; i++) {
        pad_out(p, c, has->block, SIG_CH1 + i);
        if (i < has->complementary)
            pad_out(p, c, has->block, SIG_CH1N + i);
    }
}

/* Some interrupts serve two timers. */
static void timer_irqs(nh_part *p, chip *c, int n) {
    const timer_traits *has = &traits[n];
    uint32_t on = c->tim[n].flags & c->tim[n].dier, breaks = c->tim[n].dier & BIF ? BIF | B2IF | SBIF : 0;
    const uint8_t irq[] = {has->irq_break, has->irq_update, has->irq_trigger, has->irq_compare};
    const uint32_t what[] = {c->tim[n].flags & breaks, on & UIF, on & (TIF | COMIF), on & CCIFS};
    for (int i = 0; i < 4; i++) {
        uint32_t asks = 0;
        for (int k = 0; k < 4; k++)
            if (irq[k] == irq[i])
                asks |= what[k];
        irq_share(p, c, irq[i], n, asks);
    }
}

/* Whether the edges of a line have to come to a pad */
static bool line_shows(const chip *c, int n, int line) {
    const timer *t = &c->tim[n];
    if ((line & 3) >= (line < 4 ? traits[n].channels : traits[n].complementary) || (t->trains >> line & 1))
        return false;
    return pad_connected(c, traits[n].block, line_signal(line)) &&
           (!t->trains || (channel_enable(t, line & 3) & (line < 4 ? CCE : CCNE)));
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
        watch |= trigger_events(master_mode(t, false), false);
    if (to & BIT(TELLS_TRGO2))
        watch |= trigger_events(master_mode(t, true), true);
    bool off = has->breaks && !(t->bdtr & MOE), comes_back = (t->bdtr & AOE) && !t->breaking;
    for (int i = 0; i < has->channels; i++) {
        bool seen = (to >> i & 1) || line_shows(c, n, i) || line_shows(c, n, 4 + i);
        if (!seen || !(channel_enable(t, i) & (CCE | CCNE)) || is_input(t, i))
            continue;
        if (!off)
            watch |= REFS(BIT(i));
        else if (comes_back)
            watch |= UIF;
    }
#ifndef CHIP_IS_G0
    watch |= REFS(comp_blanks(c, n));
#endif
    return watch & ~ANEW;
}

/* When the next event that is watched takes place. It tries on a copy, for as long as it takes until
 * everything repeats. */
static uint64_t next_watched(nh_part *p, chip *c, int n) {
    uint32_t watch = watched(c, n) | (trains_wait(p, c, n) ? TURNED : 0);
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
    uint64_t when = next_watched(p, c, n);
    for (int i = 0; i < has->complementary; i++)
        if ((channel_enable(t, i) & (CCE | CCNE)) == (CCE | CCNE) && (t->bdtr & MOE) && (~t->trains >> i & 0x11))
            when = later_than(c->cycle, t->turned[i] + dead_time(t, !(t->refc & BIT(i))), when);
    if (has->breaks && !(t->bdtr & MOE) && (t->bdtr & OSSI))
        when = later_than(c->cycle, t->broke + dead_time(t, false), when);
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
    if (traits[n].breaks) {
        timer_pads(p, c, n);
        timer_note(p, c, n, 0);
    }
    for (int i = 0; i < INPUTS; i++)
        if (t->settles[i] <= c->cycle)
            input_settles(p, c, n, i);
    timer_plan(p, c, n);
}

/* ----------------------------------------------------------------- inputs */

/* 29.6.3, ETF, 29.6.7, ICxF, and 29.6.20, BKF: cycles for which a new level has to last */
static uint64_t filter_time(const timer *t, uint32_t code) {
    static const uint8_t samples[] = {0, 2, 4, 8, 6, 8, 6, 8, 6, 8, 5, 6, 8, 5, 6, 8};
    static const uint8_t spacing[] = {0, 1, 1, 1, 2, 2, 4, 4, 8, 8, 16, 16, 16, 32, 32, 32};
    uint32_t unit = code < 4 ? 1 : 1u << (t->cr1 >> 8 & 3);
    return (uint64_t)samples[code] * spacing[code] * unit * t->divider;
}

/* 29.6.11: whether an input takes this edge. Both bits set mean both edges. */
static bool edge_counts(uint32_t enable, bool high) {
    return (enable & (CCP | CCNP)) == (CCP | CCNP) || high != ((enable & CCP) != 0);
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

/* UG, and what a trigger does in reset mode: 29.6.6 */
static void restart(nh_part *p, chip *c, int n, bool by_software) {
    timer *t = &c->tim[n];
    uint32_t cen = t->cr1 & CEN, what = update(t);
    if (by_software)
        t->cr1 |= cen; /* OPM stops the counter when it turns over. */
    if (centred(t))
        t->down = false;
    t->cnt = t->down ? t->arr_now : 0;
    t->tick = 0;
    trains_end(p, c, n);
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
        if (mode == RESTART || mode == RESTART_START)
            restart(p, c, n, false);
        if (mode == START || mode == RESTART_START) {
            t->cr1 |= CEN;
            timer_note(p, c, n, 0);
        } else if (mode == EXTERNAL && !(t->smcr & ECE)) {
            timer_note(p, c, n, count_edge(t, c->cycle));
        }
    }
    timer_plan(p, c, n);
}

/* 29.3.25, table 276; both inputs after their polarity */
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
        return ((t->input & BIT(input)) != 0) != ((t->ccer >> 4 * input & (CCP | CCNP)) == CCP);
    }
    for (int m = 0; m < TIMERS; m++) {
        if (!follows(c, n, m))
            continue;
        const timer *master = &c->tim[m];
        uint32_t mode = master_mode(master, false);
        if (told_to_others(m) != TELLS_TRGO)
            return master->oc & 1;
        return mode == 1 ? master->cr1 & CEN : mode >= 4 && mode < 8 && (master->refc >> (mode - 4) & 1);
    }
    return false;
}

/* 29.6.3, TS: which input is the trigger */
static void slave(nh_part *p, chip *c, int n, int input, bool high) {
    const timer *t = &c->tim[n];
    uint32_t source = trigger_source(t), enable = t->ccer >> 4 * input & 15;
    if (source == TI1_EDGES && input == 0) {
        timer_trigger(p, c, n, true);
        c->tim[n].trigger = false;
    } else if ((source == TI1_LEVEL && input == 0) || (source == TI2_LEVEL && input == 1)) {
        if ((enable & (CCP | CCNP)) == (CCP | CCNP) && slave_mode(t) != GATED)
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

/* In TIMx_AF1 and TIMx_AF2: the comparators as sources of a break, and all of them with their polarities */
#define COMP_BREAKS ((BIT(COMPARATORS) - 1) << 1)
#define BREAK_SOURCES (BIT(0) | COMP_BREAKS | BIT(9) | (COMPARATORS ? 15u << 10 : 0))

/* 29.3.18: the outputs go off at once, whatever the core does. */
static void stop_outputs(nh_part *p, chip *c, int n, uint32_t flag) {
    timer *t = &c->tim[n];
    if (t->bdtr & MOE)
        t->broke = c->cycle;
    t->bdtr &= ~MOE;
    timer_pads(p, c, n);
    timer_note(p, c, n, flag);
}

#ifdef CHIP_IS_G0
static bool input_line(const chip *c, int n, int input) {
    return pad_seen(c, traits[n].block, SIG_CH1 + input);
}
#else
/* The clock security system is a source of a break that BKE alone lets through, figure 343. */
static void timers_lose_clock(nh_part *p, chip *c) {
    for (int n = 0; n < TIMERS; n++)
        if (traits[n].breaks && (c->tim[n].bdtr & BKE)) {
            timer_sync(p, c, n);
            stop_outputs(p, c, n, SBIF);
        }
}

/* What TIMx_TISEL can choose besides the pin, tables 263 to 266, 287 to 290, 305 and 306. The comparators are 1
 * to 7. */
enum { FROM_PIN, FROM_COMP1 = 1, FROM_COMP7 = 7, FROM_LSI, FROM_LSE, FROM_HSE, FROM_MCO, FROM_RTC, FROM_NOTHING };
static uint32_t input_source(const chip *c, int n, int input) {
    static const uint8_t sources[BLOCKS][4][11] = {
        [B_TIM1] = {{0, 1, 2, 3, 4}},
        [B_TIM8] = {{0, 1, 2, 3, 4}},
        [B_TIM2] = {{0, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 6}, {0, 4}, {0, 1, 2}},
        [B_TIM3] = {{0, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 5, 6, 7}, {0, 3}},
        [B_TIM4] = {{0, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 5, 6, 7}, {0, 5}, {0, 6}},
        [B_TIM15] = {{0, FROM_LSE, 1, 2, 5, 7}, {0, 2, 3, 6, 7}},
        [B_TIM16] = {{0, 6, FROM_MCO, FROM_HSE, FROM_RTC, FROM_LSE, FROM_LSI}},
        [B_TIM17] = {{0, 5, FROM_MCO, FROM_HSE, FROM_RTC, FROM_LSE, FROM_LSI}},
#ifdef CHIP_IS_BIG
        [B_TIM5] = {{0, FROM_LSI, FROM_LSE, FROM_RTC, 1, 2, 3, 4, 5, 6, 7}, {0, 1, 2, 3, 4, 5, 6, 7}},
        [B_TIM20] = {{0, 1, 2, 3, 4}},
#endif
    };
    uint32_t select = c->tim[n].tisel >> 8 * input & 15;
    uint32_t source = select <= 10 ? sources[traits[n].block][input][select] : 0;
    return source > COMPARATORS && source <= FROM_COMP7 ? FROM_NOTHING : select && !source ? FROM_NOTHING : source;
}

static bool input_line(const chip *c, int n, int input) {
    uint32_t source = input_source(c, n, input);
    if (source == FROM_PIN)
        return pad_seen(c, traits[n].block, SIG_CH1 + input);
    if (source <= FROM_COMP7)
        return c->comp[source - 1].told;
    return source <= FROM_HSE && c->slow[source - FROM_LSI].high;
}
#endif

/* What stands before the filter of a break input: figure 343. BKINE and BKCMPxE say which sources count, BKINP and
 * BKCMPxP turn the pin and the first four comparators round before BKP. One active source is enough. A pin
 * that no pad brings reads low; the manual does not say. */
static bool break_line(const chip *c, int n, bool second) {
    const timer *t = &c->tim[n];
    uint32_t af = second ? t->af2 : t->af1;
    bool high = t->bdtr & (second ? BK2P : BKP), active = false;
    if (af & BIT(0)) {
        bool pin = pad_seen(c, traits[n].block, second ? SIG_BKIN2 : SIG_BKIN);
        active = (pin != ((af & BIT(9)) != 0)) == high;
    }
#ifndef CHIP_IS_G0
    for (int i = 0; i < COMPARATORS; i++)
        if (af & BIT(1 + i))
            active |= (c->comp[i].told != (i < 4 && (af & BIT(10 + i)))) == high;
#endif
    return active == high;
}

/* Whether a break input is active, behind the filter. */
static bool break_input(const timer *t, bool second) {
    uint32_t af = second ? t->af2 : t->af1, on = second ? BK2E : BKE, high = second ? BK2P : BKP;
    bool line = t->input & BIT(second ? INPUT_BREAK2 : INPUT_BREAK);
    return (t->bdtr & on) && (af & (BIT(0) | COMP_BREAKS)) && line == ((t->bdtr & high) != 0);
}

/* The break inputs act by their level. The first has priority over the second (29.3.18). */
static void timer_breaks(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    if (!traits[n].breaks || !t->clocked)
        return;
    bool first = break_input(t, false), second = traits[n].breaks > 1 && break_input(t, true);
    uint8_t now = first ? 1 : second ? 2 : 0, was = t->breaking;
    t->breaking = now;
    if (now && now != was)
        stop_outputs(p, c, n, (first ? BIF : 0) | (second ? B2IF : 0));
}

/* A level has passed the filter of its input. The state is that of now. */
static void input_settles(nh_part *p, chip *c, int n, int input) {
    timer *t = &c->tim[n];
    t->settles[input] = NEVER;
    t->input ^= BIT(input);
    bool high = t->input & BIT(input);
    if (input >= INPUT_BREAK) {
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
    /* 29.6.2, TI1S: the first three inputs, combined by exclusive or */
    if ((t->cr2 & TI1S) && input < 3) {
        high = __builtin_parity(t->raw & 7);
        input = 0;
    }
    timer_sync(p, c, n);
    uint32_t code = 0;
    if (input == INPUT_ETR)
        code = t->smcr >> 8 & 15;
    else if (input >= INPUT_BREAK)
        code = t->bdtr >> (input == INPUT_BREAK ? 16 : 20) & 15;
    else if (is_input(t, input))
        code = channel_mode(t, input) >> 4 & 15;
    if (high == ((t->input & BIT(input)) != 0))
        t->settles[input] = NEVER;
    else if (code)
        t->settles[input] = c->cycle + filter_time(t, code);
    else
        input_settles(p, c, n, input);
    timer_plan(p, c, n);
}

/* A break has another source, polarity or level. */
static void breaks_change(nh_part *p, chip *c, int n) {
    for (int k = 0; k < traits[n].breaks; k++)
        timer_input(p, c, n, INPUT_BREAK + k, break_line(c, n, k));
}

#ifndef CHIP_IS_G0
static void timers_hear(nh_part *p, chip *c, uint32_t source) {
    for (int n = 0; n < TIMERS; n++)
        for (int i = 0; c->tim[n].tisel && i < traits[n].channels; i++)
            if (input_source(c, n, i) == source)
                timer_input(p, c, n, i, input_line(c, n, i));
}

static void timers_hear_comp(nh_part *p, chip *c, int comp) {
    for (int n = 0; n < TIMERS; n++)
        if ((c->tim[n].af1 | c->tim[n].af2) & BIT(1 + comp))
            breaks_change(p, c, n);
    timers_hear(p, c, FROM_COMP1 + (uint32_t)comp);
}

static nh_time slow_half(const chip *c, int k, uint32_t *rest) {
    uint64_t period = k == 2 ? c->rcc.period[O_HSE] * 32 : c->rcc.period[k ? O_LSE : O_LSI];
    uint64_t half = period / 2 + *rest;
    *rest = (uint32_t)(half % 1000);
    return (nh_time)(half / 1000);
}

/* An edge of LSI, LSE or HSE / 32 */
static void slow_due(nh_part *p, chip *c, int k) {
    c->slow[k].high = !c->slow[k].high;
    wait_time(c, WAIT_SLOW_LSI + k, c->now + slow_half(c, k, &c->slow[k].rest));
    timers_hear(p, c, FROM_LSI + (uint32_t)k);
}

/* These clocks have edges here only while a timer looks at them. */
static void slow_plan(chip *c) {
    static const uint8_t from[] = {O_LSI, O_LSE, O_HSE};
    for (int k = 0; k < 3; k++) {
        bool wanted = false;
        for (int n = 0; n < TIMERS; n++)
            if (c->tim[n].tisel && c->tim[n].clocked && (k < 2 || c->tim[n].or1 & BIT(0)))
                wanted |= input_source(c, n, 0) == FROM_LSI + (uint32_t)k;
        wanted = wanted && oscillator_ready(c, from[k]);
        if (!wanted)
            wait_time(c, WAIT_SLOW_LSI + k, NEVER);
        else if (c->due[WAIT_SLOW_LSI + k] == NEVER)
            wait_time(c, WAIT_SLOW_LSI + k, c->now + slow_half(c, k, &c->slow[k].rest));
    }
}
#else
static void slow_plan(chip *c) {
    (void)c;
}
#endif

/* A pad has another level, or brings a signal to the timer or away from it. */
static void timer_in(nh_part *p, chip *c, int n, int signal, bool high) {
    int input = signal <= SIG_CH4     ? signal
                : signal == SIG_ETR   ? INPUT_ETR
                : signal == SIG_BKIN  ? INPUT_BREAK
                : signal == SIG_BKIN2 ? INPUT_BREAK2
                                      : -1;
    if (input >= INPUT_BREAK)
        breaks_change(p, c, n);
    else if (input >= 0 && (input >= traits[n].channels ? input >= INPUT_ETR : true))
        timer_input(p, c, n, input, input < INPUT_ETR ? input_line(c, n, input) : high);
    if (signal <= SIG_CH4N && c->tim[n].clocked) {
        timer_sync(p, c, n);
        timer_plan(p, c, n);
    }
}

/* -------------------------------------------------------------- registers */

static uint32_t input_levels(const chip *c, int n) {
    uint32_t levels = 0;
    for (int k = 0; k < traits[n].breaks; k++)
        levels |= (uint32_t)break_line(c, n, k) << (INPUT_BREAK + k);
    for (int i = 0; i < INPUT_ETR; i++)
        levels |= (uint32_t)input_line(c, n, i) << i;
    return levels | (uint32_t)pad_seen(c, traits[n].block, SIG_ETR) << INPUT_ETR;
}

static void timer_reset(nh_part *p, chip *c, int n) {
    timer *t = &c->tim[n];
    *t = (timer){.base = c->cycle, .af1 = 1, .af2 = 1};
    t->raw = t->input = (uint8_t)input_levels(c, n);
    t->clocked = block_on(c, traits[n].block);
    t->divider = timer_cycles(c, traits[n].block);
    t->top = traits[n].wide ? 0xffffffff : 0xffff;
    t->arr = t->arr_now = t->top;
    for (int i = 0; i < INPUTS; i++)
        t->settles[i] = NEVER;
    slow_plan(c);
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
    slow_plan(c);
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

/* A timer such as TIM14 has a channel, but no output that needs to be switched on, no slave modes and
 * no requests to the DMA. */
static bool is_plain(const timer_traits *has) {
    return has->channels && !has->breaks && !has->slave;
}

/* Which registers a timer has */
static bool timer_has(const timer_traits *has, uint32_t reg) {
    if (reg >= TIM_CCR1 && reg <= TIM_CCR4)
        return (reg - TIM_CCR1) / 4 < has->channels;
    switch (reg) {
    case TIM_CR2:
        return !is_plain(has);
    case TIM_CR1:
    case TIM_DIER:
    case TIM_SR:
    case TIM_EGR:
    case TIM_CNT:
    case TIM_PSC:
    case TIM_ARR:
        return true;
    case TIM_SMCR:
        return has->slave;
    case TIM_CCMR1:
    case TIM_CCER:
    case TIM_TISEL:
        return has->channels;
    case TIM_AF1:
    case TIM_AF2:
    case TIM_DCR:
    case TIM_DMAR:
        return has->channels && !is_plain(has);
    case TIM_OR1:
#ifdef CHIP_IS_G0
        return has->slave;
#else
        return has->channels == 1; /* 31.8.19, of TIM16 and TIM17 */
#endif
    case TIM_CCMR2:
        return has->channels > 2;
    case TIM_RCR:
    case TIM_BDTR:
    case TIM_DTR2:
        return has->breaks;
    case TIM_CCR5:
    case TIM_CCR6:
    case TIM_CCMR3:
        return has->breaks > 1;
    case TIM_ECR:
        return has->channels > 2;
    }
    return false;
}

static uint32_t timer_word(const timer *t, uint32_t reg) {
    switch (reg) {
    case TIM_CR1:
        return (t->cr1 & ~DIR) | (t->down ? DIR : 0);
    case TIM_CR2:
        return t->cr2;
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
    case TIM_CCMR3:
        return t->ccmr[2];
    case TIM_CCER:
        return t->ccer;
    case TIM_CNT:
        return t->cr1 & UIFREMAP ? (t->cnt & 0x7fffffff) | (t->flags & UIF) << 31 : t->cnt;
    case TIM_PSC:
        return t->psc;
    case TIM_ARR:
        return t->arr;
    case TIM_RCR:
        return t->repeat;
    case TIM_CCR5:
        return t->ccr[4];
    case TIM_CCR6:
        return t->ccr[5];
    case TIM_BDTR:
        return t->bdtr;
    case TIM_DTR2:
        return t->dtr2;
    case TIM_TISEL:
        return t->tisel;
    case TIM_OR1:
        return t->or1;
    case TIM_AF1:
        return t->af1;
    case TIM_AF2:
        return t->af2;
    }
    return reg >= TIM_CCR1 && reg <= TIM_CCR4 ? t->ccr[(reg - TIM_CCR1) / 4] : 0;
}

static uint32_t timer_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    timer *t = &c->tim[n];
    uint32_t word = reg & ~3u;
    if (!timer_has(&traits[n], word)) {
        /* Reserved, and read as 0. ST's library looks at SMCR of every timer whose TRGO it sets, and at CCER of each
         * that it stops, also of those without channels. */
        if (word != TIM_SMCR && word != TIM_CCER)
            no_register(p, traits[n].name, reg);
        return 0;
    }
    bool calm = count_at(t, counts_to_event(t)) > c->cycle; /* nothing happens in timer_sync() */
    timer_sync(p, c, n);
    timer_plan(p, c, n);
    bool capture_read = word >= TIM_CCR1 && word <= TIM_CCR4 && is_input(t, (int)(word - TIM_CCR1) / 4);
    if (calm && !capture_read)
        stays(p, c, count_at(t, word == TIM_CNT ? 1 : counts_to_event(t)));
    if (capture_read) {
        t->flags &= ~CCIF((int)(word - TIM_CCR1) / 4); /* 29.6.5, CC1IF */
        timer_irqs(p, c, n);
    }
    return timer_word(t, word) >> 8 * (reg & 3) & lanes(bytes);
}

static void write_cr1(nh_part *p, timer *t, const timer_traits *has, uint32_t value) {
    if (value & DITHEN)
        refuse(p, "dithering of a timer (DITHEN in TIMx_CR1)");
    if ((t->cr1 & CEN) && !(t->cr1 & CMS) && (value & CMS))
        nh_fault(p, "%s is switched to centre-aligned mode while it runs (" CITE("29.6.1", "21.4.1") ")", has->name);
    if (!has->centred)
        value &= ~(CMS | DIR);
    t->cr1 = value & 0x0bff;
    uint32_t mode = slave_mode(t);
    if (!(value & CMS) && !(mode >= ENCODER_TI1 && mode <= ENCODER_BOTH))
        t->down = value & DIR;
    if (!(value & ARPE))
        t->arr_now = t->arr;
}

static void write_cr2(nh_part *p, timer *t, const timer_traits *has, uint32_t value) {
    if (((value ^ t->cr2) & 0x5ff00) && (t->bdtr >> 8 & 3))
        nh_fault(p, "the idle levels in %s_CR2 are locked (" CITE("29.6.2", "21.4.2") ")", has->name);
    if (((value >> 4 & 7) | (value >> 22 & 8)) >= 8)
        refuse(p, "the clock of an encoder as trigger output (MMS in TIMx_CR2)");
    t->cr2 = value & (has->breaks > 1 ? 0x02f5fffdu : has->breaks ? 0x020007fdu : 0x020000f8u);
}

static void write_smcr(nh_part *p, chip *c, int n, uint32_t value) {
    timer *t = &c->tim[n];
    timer next = {.smcr = value & 0x0331ffff};
    uint32_t mode = slave_mode(&next), source = trigger_source(&next);
    if (mode > RESTART_START)
        refuse(p, "this slave mode of a timer (SMS above 8 in TIMx_SMCR)");
    if (value & (BIT(24) | BIT(25)))
        refuse(p, "a preloaded slave mode (SMSPE in TIMx_SMCR)");
    if (value & BIT(3))
        refuse(p, "clearing OCxREF by ETR (OCCS in TIMx_SMCR)");
    if (slave_mode(t) && mode && source != trigger_source(t))
        nh_fault(p, "TS in %s_SMCR changes while a slave mode is selected (" CITE("29.6.3", "21.4.3") ")",
                 traits[n].name);
    t->smcr = next.smcr;
    if (mode >= RESTART && (source < 4 || source >= 8)) {
        bool found = false;
        for (int m = 0; m < TIMERS; m++)
            found |= follows(c, n, m);
        if (!found)
            nh_fault(p, "%s takes its trigger from an input that is not connected on this chip (TS is %u)",
                     traits[n].name, (unsigned)source);
    }
    /* The master may have run on without anybody who listened. */
    for (int m = 0; m < TIMERS; m++) {
        if (!follows(c, n, m) || !c->tim[m].clocked)
            continue;
        timer_sync(p, c, m);
        timer_plan(p, c, m);
    }
}

static void write_ccmr(nh_part *p, timer *t, int half, uint32_t value) {
    uint32_t old = t->ccmr[half];
    t->ccmr[half] = value;
    for (int k = 0; k < 2; k++) {
        int i = 2 * half + k;
        uint32_t now = value >> 8 * k, before = old >> 8 * k, mode = (now >> 4 & 7) | (now >> 13 & 8);
        if (half == 2 && (now & CC_SELECT))
            refuse(p, "a capture on channel 5 or 6 of a timer");
        if (((now ^ before) & CC_SELECT) && (t->ccer >> 4 * i & CCE))
            nh_fault(p, "CC%dS in TIMx_CCMRx changes while the channel is on (" CITE("29.6.7", "21.4.7") ")", i + 1);
        if ((now & CC_SELECT) == CC_SELECT)
            refuse(p, "TRC as input of a capture channel (CCxS = 11b)");
        if (now & CC_SELECT)
            continue;
        if (now & (OCFE | OCCE))
            refuse(p, "OCxFE and OCxCE in TIMx_CCMRx");
        if (mode >= 8 && mode < 12)
            refuse(p, "retriggerable one-pulse mode and pulses on compare (OCxM from 8 to 11)");
        if (!(now & OCPE))
            t->ccr_now[i] = t->ccr[i] & t->top;
    }
    uint32_t kept = t->cr2 & CCPC ? OC_MODES : 0;
    t->ccmr_now[half] = (value & ~kept) | (t->ccmr_now[half] & kept);
}

static void write_ccer(nh_part *p, timer *t, const timer_traits *has, uint32_t value) {
    uint32_t mask = 0;
    for (int i = 0; i < has->channels; i++)
        mask |= (i < has->complementary ? 15u : CCE | CCP | CCNP) << 4 * i;
    if (has->breaks > 1)
        mask |= 0x330000;
    if (((value ^ t->ccer) & 0xaaaa) && (t->bdtr >> 8 & 3) >= 2)
        nh_fault(p, "the polarities in %s_CCER are locked (" CITE("29.6.11", "21.4.11") ")", has->name);
    t->ccer = value & mask;
    t->ccer_now = t->cr2 & CCPC ? (t->ccer & ~OC_ENABLES) | (t->ccer_now & OC_ENABLES) : t->ccer;
    for (int i = 0; i < 4; i++)
        if (!(value >> 4 * i & CCE))
            t->captured[i] = 0; /* 29.6.7, IC1PSC */
}

/* 29.6.20: LOCK is written once, and closes more and more bits. */
static void write_bdtr(nh_part *p, chip *c, int n, uint32_t value) {
    timer *t = &c->tim[n];
    uint32_t lock = t->bdtr >> 8 & 3, fixed = 0;
    if (value & (BIT(28) | BIT(29)))
        refuse(p, "a break input that is an output as well (BKBID in TIMx_BDTR)");
    if (traits[n].breaks > 1 && (value & BK2E) && (value & (OSSI | OSSR)) != (OSSI | OSSR))
        nh_fault(p, "%s uses its second break without OSSI and OSSR (" CITE("29.6.20", "21.4.20") ")", traits[n].name);
    value &= traits[n].breaks > 1 ? 0x03ffffff : 0x000fffff;
    if (lock)
        fixed |= 3 << 8;
    if (lock >= 1)
        fixed |= 0x03ff00ff | BKE | BKP | AOE;
    if (lock >= 2)
        fixed |= OSSR | OSSI;
    if ((value ^ t->bdtr) & fixed & ~(3u << 8))
        nh_fault(p, "%s_BDTR is locked at level %u and keeps some bits (" CITE("29.6.20", "21.4.20") ")",
                 traits[n].name, (unsigned)lock);
    bool was_on = t->bdtr & MOE;
    t->bdtr = (value & ~fixed) | (t->bdtr & fixed);
    if (was_on && !(t->bdtr & MOE))
        t->broke = c->cycle;
    breaks_change(p, c, n);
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
    if ((value & BIF) && has->breaks)
        stop_outputs(p, c, n, BIF);
    if ((value & B2IF) && has->breaks > 1)
        stop_outputs(p, c, n, B2IF);
    if (value & UIF)
        restart(p, c, n, true);
}

static void write_compare(timer *t, int channel, uint32_t value) {
    if (is_input(t, channel))
        return; /* 29.6.16: read-only then */
    t->ccr[channel] = value & (channel == 4 ? 0xe000ffffu : t->top);
    if (!(channel_mode(t, channel) & OCPE))
        t->ccr_now[channel] = value & t->top;
}

static void write_tisel(nh_part *p, chip *c, int n, uint32_t value) {
#ifdef CHIP_IS_G0
    (void)c;
    (void)n;
    if (value)
        refuse(p, "another input of a timer than its pin (TIMx_TISEL)");
}
#else
    timer *t = &c->tim[n];
    t->tisel = value & 0x0f0f0f0f >> 8 * (4 - traits[n].channels);
    for (int i = 0; i < traits[n].channels; i++) {
        uint32_t source = input_source(c, n, i);
        if (source == FROM_NOTHING)
            nh_fault(p, "TI%dSEL in %s_TISEL chooses an input that is reserved", i + 1, traits[n].name);
        else if (source > FROM_HSE)
            refuse(p, "MCO or the calendar as input of a timer (TIMx_TISEL)");
    }
    slow_plan(c);
    for (int i = 0; i < traits[n].channels; i++)
        timer_input(p, c, n, i, input_line(c, n, i));
}
#endif

static void timer_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    timer *t = &c->tim[n];
    const timer_traits *has = &traits[n];
    uint32_t word = reg & ~3u;
    if (!timer_has(has, word)) {
        if ((word == TIM_SMCR || word == TIM_CCER) && !value)
            return; /* as ST's library does with every timer */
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
        t->trigger = trigger_level(c, n);
        break;
    case TIM_DIER:
        if (value & 0x00f00000)
            refuse(p, "interrupts of the encoder's index and errors (TIMx_DIER)");
        t->dier = value & (has->breaks > 1 ? 0x7fff
                           : has->breaks   ? 0x23e7 | 0x4040
                           : is_plain(has) ? 3
                           : has->channels ? 0x5f5f
                                           : 0x101);
        for (int i = 0; i < 7; i++)
            if (!(t->dier >> (8 + i) & 1))
                dma_forget(c, timer_request(has, i));
        break;
    case TIM_SR:
        t->flags &= value;
        if (t->breaking)
            t->flags |= t->breaking == 1 ? BIF : B2IF;
        break;
    case TIM_EGR:
        timer_generate(p, c, n, value);
        break;
    case TIM_CCMR1:
    case TIM_CCMR2:
        write_ccmr(p, t, word == TIM_CCMR2, value);
        break;
    case TIM_CCMR3:
        write_ccmr(p, t, 2, value);
        break;
    case TIM_CCER:
        write_ccer(p, t, has, value);
        t->trigger = trigger_level(c, n);
        break;
    case TIM_CNT:
        t->cnt = value & t->top;
        trains_end(p, c, n);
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
        t->repeat = value & (BIT(has->repeat_bits) - 1);
        break;
    case TIM_CCR5:
    case TIM_CCR6:
        write_compare(t, word == TIM_CCR5 ? 4 : 5, value);
        break;
    case TIM_BDTR:
        write_bdtr(p, c, n, value);
        break;
    case TIM_DTR2:
        if (value & BIT(17))
            refuse(p, "a preloaded dead time (DTPE in TIMx_DTR2)");
        t->dtr2 = value & 0x100ff;
        break;
    case TIM_ECR:
        if (value)
            refuse(p, "the index and the pulses of an encoder (TIMx_ECR)");
        break;
    case TIM_TISEL:
        write_tisel(p, c, n, value);
        break;
    case TIM_AF1:
    case TIM_AF2:
        if (value & ~BREAK_SOURCES)
            nh_fault(p, "%s is not modelled",
                     word == TIM_AF1 ? "another source of a timer's break or ETR than these (TIMx_AF1)"
                                     : "a comparator that clears OCxREF (OCRSEL in TIMx_AF2)");
        if (((value ^ (word == TIM_AF1 ? t->af1 : t->af2)) & BREAK_SOURCES) && (t->bdtr >> 8 & 3)) {
            nh_fault(p, "%s_AF1 and AF2 are locked by LOCK in TIMx_BDTR (" CITE("29.6.27", "21.4.27") ")",
                     traits[n].name);
            break;
        }
        *(word == TIM_AF1 ? &t->af1 : &t->af2) = value & BREAK_SOURCES;
        breaks_change(p, c, n);
        timer_breaks(p, c, n);
        break;
    case TIM_OR1:
#ifdef CHIP_IS_G0
        if (value)
            refuse(p, "a comparator that clears OCxREF (TIMx_OR1)");
#else
        t->or1 = value & BIT(0);
        slow_plan(c);
#endif
        break;
    case TIM_DCR:
    case TIM_DMAR:
        if (value)
            refuse(p, "a burst of a timer's DMA requests (TIMx_DCR)");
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
