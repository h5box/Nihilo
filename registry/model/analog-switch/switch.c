/* Analog switches whose numbers stand in the package. The circuit elements `x0`, `x1` .. join the common pin of the
 * first switch with what it chooses at address 0, 1 ..; one that is missing means that it chooses nothing there. `y0`
 * .. are those of the second, `z0` and `z1` those of the third. A new address opens the old way before the next one
 * closes, at the latest at the same moment.
 *
 * Pins: VCC; SEL, IN, S, C or the address A0 A1 A2 or S0 S1 S2, lowest first; SEL1 and SEL2, or IN1 and IN2, where each
 * switch has its own, A, B and C if there are three; EN, OE, E or INH for all, at work while it has the level `enable`.
 * Parameters: `ron_1` .. `ron_3` at the supplies `volts_1` .. `volts_3`, the lowest first, between them and beyond them
 * along 1 / volts; `on` and `off`, the times until a way conducts and until it does not; `quiet`, the supply current.
 *
 * Left out: that the resistance goes with the signal, the charge that a switch injects, and the way from a signal
 * beyond the supply into the other switches. */
#include "nh_model.h"

#if defined ELEM_Z0_RON || defined ELEM_Z1_RON
#define SWITCHES 3
#elif defined ELEM_Y0_RON || defined ELEM_Y1_RON
#define SWITCHES 2
#else
#define SWITCHES 1
#endif

static const int address[] = {
#if SWITCHES == 3
    PIN_A,
/* S0 first: where the address is S0 S1 S2, the ways can be A0 A1 .. An S3 beside A0 is a way, for no address is so
 * long. */
#elif defined PIN_S0 && !(defined PIN_A0 && defined PIN_S3)
    PIN_S0,
#ifdef PIN_S1
    PIN_S1,
#endif
#ifdef PIN_S2
    PIN_S2,
#endif
#elif defined PIN_A0
    PIN_A0,
#ifdef PIN_A1
    PIN_A1,
#endif
#ifdef PIN_A2
    PIN_A2,
#endif
#elif defined PIN_SEL1
    PIN_SEL1,
#elif defined PIN_IN1
    PIN_IN1,
#elif defined PIN_SEL
    PIN_SEL,
#elif defined PIN_IN
    PIN_IN,
#elif defined PIN_S
    PIN_S,
#else
    PIN_C,
#endif
};
#define ADDRESSES ((int)(sizeof address / sizeof *address))

/* The address of the second switch, if it has one of its own. */
#if SWITCHES == 3
#define SECOND PIN_B
#elif defined PIN_SEL2
#define SECOND PIN_SEL2
#elif defined PIN_IN2
#define SECOND PIN_IN2
#endif

#if defined PIN_EN
#define ENABLE PIN_EN
#elif defined PIN_OE
#define ENABLE PIN_OE
#elif defined PIN_E
#define ENABLE PIN_E
#elif defined PIN_INH
#define ENABLE PIN_INH
#endif

enum { NONE = -1, WAYS = 8 };

typedef struct way {
    bool there;
    int closed, ron;
} way;

#define WAY(name)                                                                                                      \
    { true, ELEM_##name##_CLOSED, ELEM_##name##_RON }
static const way ways[SWITCHES][WAYS] = {
    {
#ifdef ELEM_X0_RON
        [0] = WAY(X0),
#endif
#ifdef ELEM_X1_RON
        [1] = WAY(X1),
#endif
#ifdef ELEM_X2_RON
        [2] = WAY(X2),
#endif
#ifdef ELEM_X3_RON
        [3] = WAY(X3),
#endif
#ifdef ELEM_X4_RON
        [4] = WAY(X4),
#endif
#ifdef ELEM_X5_RON
        [5] = WAY(X5),
#endif
#ifdef ELEM_X6_RON
        [6] = WAY(X6),
#endif
#ifdef ELEM_X7_RON
        [7] = WAY(X7),
#endif
    },
#if SWITCHES >= 2
    {
#ifdef ELEM_Y0_RON
        [0] = WAY(Y0),
#endif
#ifdef ELEM_Y1_RON
        [1] = WAY(Y1),
#endif
#ifdef ELEM_Y2_RON
        [2] = WAY(Y2),
#endif
#ifdef ELEM_Y3_RON
        [3] = WAY(Y3),
#endif
    },
#endif
#if SWITCHES == 3
    {
#ifdef ELEM_Z0_RON
        [0] = WAY(Z0),
#endif
#ifdef ELEM_Z1_RON
        [1] = WAY(Z1),
#endif
    },
#endif
};

/* The supply is looked at more and more rarely after it came. */
#define FIRST_LOOK (100 * NH_US)
#define LAST_LOOK (5 * NH_MS)

typedef struct analog_switch {
    struct {
        nh_time open, close; /* NH_NEVER: nothing is on its way */
        int closed, next;    /* way or NONE */
    } of[SWITCHES];
    nh_time look, pause;
    double volts; /* at the supply, when the resistance was set */
} analog_switch;

static double resistance(nh_part *p, double volts) {
    static const int at[3] = {PARAM_VOLTS_1, PARAM_VOLTS_2, PARAM_VOLTS_3};
    static const int ron[3] = {PARAM_RON_1, PARAM_RON_2, PARAM_RON_3};
    int i = volts <= nh_param(p, at[1]) ? 0 : 1;
    double low = 1 / nh_param(p, at[i]), high = 1 / nh_param(p, at[i + 1]);
    double first = nh_param(p, ron[i]), second = nh_param(p, ron[i + 1]);
    double value = low > high ? second + (1 / volts - high) / (low - high) * (first - second) : second;
    double least = nh_param(p, ron[2]) / 2; /* far above the table */
    return value > least ? value : least;
}

static void look(nh_part *p, analog_switch *s, bool first) {
    double volts = nh_volts(p, PIN_VCC);
    volts = volts > 0.5 ? volts : 0.5;
    double change = volts - s->volts;
    if (first || change > 0.02 * volts || change < -0.02 * volts) {
        double ohms = resistance(p, volts);
        s->volts = volts;
        for (int k = 0; k < SWITCHES; k++)
            for (int i = 0; i < WAYS; i++)
                if (ways[k][i].there)
                    nh_tune(p, ways[k][i].ron, ohms);
    }
    s->pause = s->pause * 2 < LAST_LOOK ? s->pause * 2 : LAST_LOOK;
    s->look = nh_now(p) + s->pause;
}

static void set(nh_part *p, int k, int way, bool closed) {
    if (way != NONE)
        nh_tune(p, ways[k][way].closed, closed);
}

static int wanted(nh_part *p, int k) {
    int i = 0;
#ifdef ENABLE
    if (nh_level(p, ENABLE) != (nh_param(p, PARAM_ENABLE) > 0.5))
        return NONE;
#endif
#ifdef SECOND
    if (k == 1)
        return ways[1][nh_level(p, SECOND)].there ? nh_level(p, SECOND) : NONE;
#endif
#if SWITCHES == 3
    if (k == 2)
        return ways[2][nh_level(p, PIN_C)].there ? nh_level(p, PIN_C) : NONE;
#endif
    for (int bit = 0; bit < ADDRESSES; bit++)
        i |= nh_level(p, address[bit]) << bit;
    return ways[k][i].there ? i : NONE;
}

static void ask(nh_part *p, const analog_switch *s) {
    nh_time next = s->look;
    for (int k = 0; k < SWITCHES; k++) {
        next = s->of[k].open < next ? s->of[k].open : next;
        next = s->of[k].close < next ? s->of[k].close : next;
    }
    nh_wake_at(p, next);
}

static nh_time after(nh_part *p, int param) {
    return nh_now(p) + (nh_time)(nh_param(p, param) * 1e12 + 0.5);
}

static void decide(nh_part *p, analog_switch *s, int k) {
    int next = wanted(p, k);
    if (next == s->of[k].next)
        return;
    s->of[k].next = next;
    s->of[k].close = NH_NEVER;
    if (next == s->of[k].closed) { /* back before anything has happened */
        s->of[k].open = NH_NEVER;
        return;
    }
    if (s->of[k].closed != NONE && s->of[k].open == NH_NEVER)
        s->of[k].open = after(p, PARAM_OFF);
    if (next != NONE)
        s->of[k].close = after(p, PARAM_ON);
}

static void power(nh_part *p, void *state, bool on) {
    analog_switch *s = state;
    if (!on)
        return;
    s->pause = FIRST_LOOK / 2;
    look(p, s, true);
    for (int k = 0; k < SWITCHES; k++) {
        /* The runtime has opened the switches. */
        s->of[k].open = s->of[k].close = NH_NEVER;
        s->of[k].closed = s->of[k].next = wanted(p, k);
        set(p, k, s->of[k].closed, true);
    }
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET));
    ask(p, s);
}

static void wake(nh_part *p, void *state) {
    analog_switch *s = state;
    nh_time now = nh_now(p);
    if (s->look <= now)
        look(p, s, false);
    for (int k = 0; k < SWITCHES; k++) {
        if (s->of[k].open <= now) {
            set(p, k, s->of[k].closed, false);
            s->of[k].closed = NONE;
            s->of[k].open = NH_NEVER;
        }
        if (s->of[k].close <= now) {
            /* A part whose table has it close sooner than it opens lets the old way go here: they never overlap. */
            if (s->of[k].open != NH_NEVER) {
                set(p, k, s->of[k].closed, false);
                s->of[k].open = NH_NEVER;
            }
            set(p, k, s->of[k].next, true);
            s->of[k].closed = s->of[k].next;
            s->of[k].close = NH_NEVER;
        }
    }
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    for (int k = 0; k < SWITCHES; k++)
        decide(p, state, k);
    ask(p, state);
}

const nh_model analog_switch_model = {
    .name = "analog-switch",
    .state_size = sizeof(analog_switch),
    .power = power,
    .wake = wake,
    .edge = edge,
};
