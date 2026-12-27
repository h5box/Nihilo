/* A switch from one supply to one output that holds the current at a limit, which a resistor sets. A known current
 * makes a voltage across that, which says how large it is. The part has these params: on_level          number      1:
 * it is on while its enable pin is high, 0: while that is low ohms_1, amps_1 .. resistance, current   up to four lines
 * of the maker's table, resistances rising; 0: no line least_ohms, most_ohms  resistance       what the maker allows
 * there tied              current     the limit with the pin at the supply; 0: the maker names none tells time so long
 * it holds the current before the fault pin says so busy              current     its own while it is on, without what
 * `self` takes and in its circuit `ldo pass IN OUT GND RUN`, `supply on RUN GND`, `load probe IN ILIM`, and `switch
 * discharge` if it has one. Between two lines the current follows a power of the resistance, as in the formulas of the
 * makers. */
#include "nh_math.h"
#include "nh_model.h"

#if defined PIN_ILIM
#define SET PIN_ILIM
#elif defined PIN_ISET
#define SET PIN_ISET
#elif defined PIN_ILM
#define SET PIN_ILM
#elif defined PIN_RSET
#define SET PIN_RSET
#elif defined PIN_SET
#define SET PIN_SET
#endif

#if defined PIN_EN
#define ENABLE PIN_EN
#elif defined PIN_NEN
#define ENABLE PIN_NEN
#elif defined PIN_ENB
#define ENABLE PIN_ENB
#elif defined PIN_ON
#define ENABLE PIN_ON
#endif

#if defined PIN_FAULT
#define TELLS PIN_FAULT
#elif defined PIN_NFAULT
#define TELLS PIN_NFAULT
#elif defined PIN_FLT
#define TELLS PIN_FLT
#elif defined PIN_NFLT
#define TELLS PIN_NFLT
#elif defined PIN_OC
#define TELLS PIN_OC
#endif

#define PROBE_AMPS 5e-6
/* The pin needs a moment after the current has come. */
#define SETTLE (20 * NH_US)
#define LOOK (500 * NH_US)
#define LINES 4

typedef struct limited {
    bool asks, ready;
    nh_time until, held; /* the end of SETTLE; since when it holds the current, 0: it does not */
    double amps;
} limited;

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * (double)NH_S);
}

static double limit_of(nh_part *p) {
    static const int OHMS[LINES] = {PARAM_OHMS_1, PARAM_OHMS_2, PARAM_OHMS_3, PARAM_OHMS_4};
    static const int AMPS[LINES] = {PARAM_AMPS_1, PARAM_AMPS_2, PARAM_AMPS_3, PARAM_AMPS_4};
    double at = nh_volts(p, SET), least = nh_param(p, PARAM_LEAST_OHMS), most = nh_param(p, PARAM_MOST_OHMS);
    double tied = nh_param(p, PARAM_TIED);
    if (tied > 0 && at > nh_volts(p, PIN_IN) - 0.05)
        return tied;
    double ohms = at / PROBE_AMPS;
    if (ohms < 0.98 * least || ohms > 1.02 * most)
        nh_fault(p, "%.0f ohm set no limit: the maker allows %.0f to %.0f ohm", ohms, least, most);
    ohms = ohms < least ? least : ohms > most ? most : ohms;
    int count = 0;
    while (count < LINES && nh_param(p, OHMS[count]) > 0)
        count++;
    if (count == 1)
        return nh_param(p, AMPS[0]) * nh_param(p, OHMS[0]) / ohms;
    int i = 1;
    while (i < count - 1 && ohms > nh_param(p, OHMS[i]))
        i++;
    double from = nh_param(p, OHMS[i - 1]), to = nh_param(p, OHMS[i]);
    double first = nh_param(p, AMPS[i - 1]), second = nh_param(p, AMPS[i]);
    return first * nh_exp(nh_log(second / first) * nh_log(ohms / from) / nh_log(to / from));
}

static void tell(nh_part *p, limited *s) {
#ifdef TELLS
    bool says = s->held && nh_now(p) >= s->held + ticks(nh_param(p, PARAM_TELLS));
    nh_drive(p, TELLS, says ? NH_LOW : NH_Z);
#else
    (void)p, (void)s;
#endif
}

static void follow(nh_part *p, limited *s) {
    bool on = nh_level(p, ENABLE) == (nh_param(p, PARAM_ON_LEVEL) > 0);
    if (on != s->asks) {
        s->asks = on;
        s->ready = false;
        s->held = 0;
        s->until = nh_now(p) + SETTLE;
        nh_tune(p, ELEM_PROBE_AMPS, on ? PROBE_AMPS : 0);
        nh_load(p, PIN_IN, on ? nh_param(p, PARAM_BUSY) - PROBE_AMPS : 0);
        nh_wake_at(p, on ? s->until : NH_NEVER);
    }
    if (on && s->ready) {
        s->amps = limit_of(p) * nh_stimulus(p, STIM_SHARE);
        nh_tune(p, ELEM_PASS_LIMIT, s->amps);
    }
    nh_tune(p, ELEM_ON_VOLTS, on && s->ready ? 2 : 0);
#ifdef ELEM_DISCHARGE_CLOSED
    nh_tune(p, ELEM_DISCHARGE_CLOSED, !on);
#endif
    tell(p, s);
}

static void power(nh_part *p, void *state, bool on) {
    limited *s = state;
    *s = (limited){0};
    if (on)
        follow(p, s);
}

static void wake(nh_part *p, void *state) {
    limited *s = state;
    if (!s->asks)
        return;
    if (!s->ready && nh_now(p) >= s->until) {
        s->ready = true;
        follow(p, s);
    } else if (s->ready) {
        bool holds = nh_amps(p, ELEMENT_PASS) > 0.98 * s->amps;
        s->held = !holds ? 0 : s->held ? s->held : nh_now(p);
        tell(p, s);
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == ENABLE)
        follow(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    follow(p, state);
}

const nh_model limited_model = {
    .name = "limited",
    .state_size = sizeof(limited),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
