/* Analog multiplexers: CD4051B, CD4052B, CD74HC4067, SN74LVC1G3157. The address closes one switch of
 * each common pin; a new address opens the old switch before the next one closes.
 *
 * The part has switches `x0`, `x1` .. in `model`, and `y0` .. if it has a second common pin that the
 * same address turns. Its columns `ron_*`, `on_*` and `off_*` hold at the supplies `volts_*`, the
 * lowest first; between them and beyond them they go with 1 / volts.
 *
 * Left out: the clamp diodes of the parts with VEE, that the resistance goes with the signal, too, the charge that a
 * switch injects, and the way from a signal beyond the supplies into the other switches. Signals beyond VDD and VEE are
 * only looked at every few milliseconds. */
#include "nh_model.h"

static const int address[] = {
#if defined PIN_S3
    PIN_S0,
    PIN_S1,
    PIN_S2,
    PIN_S3,
#elif defined PIN_S
    PIN_S,
#else
    PIN_A,
    PIN_B,
#ifdef PIN_C
    PIN_C,
#endif
#endif
};
#define ADDRESSES ((int)(sizeof address / sizeof *address))

/* High opens all switches. */
#if defined PIN_INH
#define DISABLE PIN_INH
#elif defined PIN_E
#define DISABLE PIN_E
#endif

#ifdef PIN_VDD
#define SUPPLY PIN_VDD
#else
#define SUPPLY PIN_VCC
#endif

typedef struct way {
    int closed, ron;
} way;

#define WAY(name)                                                                                                      \
    { ELEM_##name##_CLOSED, ELEM_##name##_RON }
static const way x[] = {
    WAY(X0), WAY(X1),
#ifdef ELEM_X2_RON
    WAY(X2), WAY(X3),
#endif
#ifdef ELEM_X4_RON
    WAY(X4), WAY(X5), WAY(X6),  WAY(X7),
#endif
#ifdef ELEM_X8_RON
    WAY(X8), WAY(X9), WAY(X10), WAY(X11), WAY(X12), WAY(X13), WAY(X14), WAY(X15),
#endif
};
#ifdef ELEM_Y0_RON
static const way y[] = {WAY(Y0), WAY(Y1), WAY(Y2), WAY(Y3)};
#endif

/* Without a pin for the lowest supply the cells of the pins have their limits and clamps. */
#ifdef PIN_VEE
static const int signals[] = {
#ifdef PIN_COM
    PIN_COM, PIN_CH0, PIN_CH1, PIN_CH2, PIN_CH3, PIN_CH4, PIN_CH5, PIN_CH6, PIN_CH7,
#else
    PIN_XCOM, PIN_XCH0, PIN_XCH1, PIN_XCH2, PIN_XCH3, PIN_YCOM, PIN_YCH0, PIN_YCH1, PIN_YCH2, PIN_YCH3,
#endif
};
#define SIGNALS ((int)(sizeof signals / sizeof *signals))
#define BEYOND 0.5
/* Signals may be earlier than the supply for a moment: it counts what is found at two looks. */
#define LASTING 2
#endif

/* The supply is looked at more and more rarely after it came. */
#define FIRST_LOOK (100 * NH_US)
#define LAST_LOOK (5 * NH_MS)

enum { NONE = -1 };

typedef struct multiplexer {
    nh_time open, close, look, pause; /* NH_NEVER: nothing is on its way */
    int closed, next;                 /* switch or NONE */
    double volts;                     /* across the switches, when the resistance was set */
    int below, beyond;                /* how often VEE, or a signal, was found where it must not be */
} multiplexer;

static double span(nh_part *p) {
    double volts = nh_volts(p, SUPPLY);
#ifdef PIN_VEE
    volts -= nh_volts(p, PIN_VEE);
#endif
    return volts > 0.5 ? volts : 0.5;
}

static double at_supply(nh_part *p, const int column[3], double volts) {
    static const int at[3] = {PARAM_VOLTS_1, PARAM_VOLTS_2, PARAM_VOLTS_3};
    int i = volts <= nh_param(p, at[1]) ? 0 : 1;
    double low = 1 / nh_param(p, at[i]), high = 1 / nh_param(p, at[i + 1]);
    double first = nh_param(p, column[i]), second = nh_param(p, column[i + 1]);
    double value = second + (1 / volts - high) / (low - high) * (first - second);
    double least = nh_param(p, column[2]) / 2; /* far above the table */
    return value > least ? value : least;
}

static nh_time ticks(nh_part *p, const int column[3]) {
    return (nh_time)(at_supply(p, column, span(p)) * 1e12 + 0.5);
}

static void set(nh_part *p, int i, int closed) {
    nh_tune(p, x[i].closed, closed);
#ifdef ELEM_Y0_RON
    nh_tune(p, y[i].closed, closed);
#endif
}

static void set_resistance(nh_part *p, multiplexer *s) {
    static const int ron[3] = {PARAM_RON_1, PARAM_RON_2, PARAM_RON_3};
    double ohms;
    s->volts = span(p);
    ohms = at_supply(p, ron, s->volts);
    for (int i = 0; i < 1 << ADDRESSES; i++) {
        nh_tune(p, x[i].ron, ohms);
#ifdef ELEM_Y0_RON
        nh_tune(p, y[i].ron, ohms);
#endif
    }
}

#ifdef PIN_VEE
static void watch(nh_part *p, multiplexer *s) {
    double low = nh_volts(p, PIN_VEE), high = nh_volts(p, SUPPLY);
    int beyond = -1;
    s->below = low > BEYOND ? s->below + 1 : 0;
    if (s->below == LASTING)
        nh_fault(p, "VEE has %.1f V, it must not be above VSS", low);
    for (int i = 0; i < SIGNALS && beyond < 0; i++)
        if (nh_volts(p, signals[i]) > high + BEYOND || nh_volts(p, signals[i]) < low - BEYOND)
            beyond = signals[i];
    s->beyond = beyond >= 0 ? s->beyond + 1 : 0;
    if (s->beyond == LASTING)
        nh_fault(p, "a signal of %.1f V, outside of VEE and VDD, %.1f V and %.1f V", nh_volts(p, beyond), low, high);
}
#endif

static void look(nh_part *p, multiplexer *s) {
    double volts = span(p), change = volts - s->volts;
    if (change > 0.02 * volts || change < -0.02 * volts)
        set_resistance(p, s);
#ifdef PIN_VEE
    watch(p, s);
#endif
    s->pause = s->pause * 2 < LAST_LOOK ? s->pause * 2 : LAST_LOOK;
    s->look = nh_now(p) + s->pause;
}

static int wanted(nh_part *p) {
    int i = 0;
#ifdef DISABLE
    if (nh_level(p, DISABLE))
        return NONE;
#endif
    for (int bit = 0; bit < ADDRESSES; bit++)
        i |= nh_level(p, address[bit]) << bit;
    return i;
}

static void ask(nh_part *p, const multiplexer *s) {
    nh_time next = s->look;
    next = s->open < next ? s->open : next;
    nh_wake_at(p, s->close < next ? s->close : next);
}

static void decide(nh_part *p, multiplexer *s) {
    static const int on[3] = {PARAM_ON_1, PARAM_ON_2, PARAM_ON_3};
    static const int off[3] = {PARAM_OFF_1, PARAM_OFF_2, PARAM_OFF_3};
    int next = wanted(p);
    if (next == s->next)
        return;
    s->next = next;
    s->close = NH_NEVER;
    if (next == s->closed) { /* back before anything has happened */
        s->open = NH_NEVER;
        return;
    }
    if (s->closed != NONE && s->open == NH_NEVER)
        s->open = nh_now(p) + ticks(p, off);
    if (next != NONE)
        s->close = nh_now(p) + ticks(p, on);
}

static void power(nh_part *p, void *state, bool on) {
    multiplexer *s = state;
    if (!on)
        return;
    /* The runtime has opened the switches. */
    s->open = s->close = NH_NEVER;
    s->closed = s->next = wanted(p);
    s->pause = FIRST_LOOK / 2;
    s->below = s->beyond = 0;
    set_resistance(p, s);
    look(p, s);
    if (s->closed != NONE)
        set(p, s->closed, 1);
    nh_load(p, SUPPLY, nh_param(p, PARAM_QUIET));
    ask(p, s);
}

static void wake(nh_part *p, void *state) {
    multiplexer *s = state;
    nh_time now = nh_now(p);
    if (s->look <= now)
        look(p, s);
    if (s->open <= now) {
        set(p, s->closed, 0);
        s->closed = NONE;
        s->open = NH_NEVER;
    }
    if (s->close <= now) {
        set(p, s->next, 1);
        s->closed = s->next;
        s->close = NH_NEVER;
    }
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    decide(p, state);
    ask(p, state);
}

const nh_model multiplexer_model = {
    .name = "multiplexer",
    .state_size = sizeof(multiplexer),
    .power = power,
    .wake = wake,
    .edge = edge,
};
