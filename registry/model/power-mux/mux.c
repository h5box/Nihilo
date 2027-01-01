/* Two switches from two supplies to one output, of which one conducts at most. In the circuit of the part stand, for
 * n = 1 and 2, `ldo pass_n VINn VOUT GND RUN_n` and `supply on_n RUN_n GND`. An `ldo` lets nothing back into its
 * input, as such a part does but for some ten millivolts.
 *
 * With pins MODE and PR1: while MODE is high, PR1 says which supply it is, the first for high; while MODE is low, the
 * higher one is taken, or none with PR1 high. With a pin ON in their place, the higher one while ON is low. ST is low
 * unless the first is taken.
 *
 * The parameters: least     voltage  the part works from it on, by the higher of its supplies
 *                 margin    voltage  by so much the other supply has to be higher before it is taken instead
 *                 wait      time     until an empty output rises, and
 *                 ramp      time     `soft_start` of its `ldo` then
 *                 change    time     between one supply and the other, in which nothing holds the output
 *                 quiet     current  out of the higher supply while one is taken, and
 *                 rest_amps current  while none is */
#include "nh_model.h"

#define EMPTY 1.0 /* V; an output below it gets the slow start */
#define AT_ONCE 1e-6
/* How closely it follows two supplies that come near each other, and how often it looks where nobody calls it. */
#define NEAR 0.01
#define LOOK (50 * NH_US)

typedef struct mux {
    int taken, next; /* 1 or 2; 0: none */
    nh_time due;     /* when `next` is taken */
    bool works;
} mux;

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * (double)NH_S);
}

static void conduct(nh_part *p, int which, bool on) {
    if (which == 1)
        nh_tune(p, ELEM_ON_1_VOLTS, on ? 2 : 0);
    else if (which == 2)
        nh_tune(p, ELEM_ON_2_VOLTS, on ? 2 : 0);
}

static int higher(nh_part *p, const mux *s) {
    double first = nh_volts(p, PIN_VIN1), second = nh_volts(p, PIN_VIN2), margin = nh_param(p, PARAM_MARGIN);
    first += s->next == 1 ? margin : 0;
    second += s->next == 2 ? margin : 0;
    return second > first ? 2 : 1;
}

/* Which supply the pins ask for. */
static int asked(nh_part *p, const mux *s) {
    double least = nh_param(p, PARAM_LEAST);
#ifdef PIN_MODE
    bool first = nh_level(p, PIN_PR1);
    if (nh_level(p, PIN_MODE))
        return nh_volts(p, first ? PIN_VIN1 : PIN_VIN2) < least ? 0 : first ? 1 : 2;
    bool off = first;
#else
    bool off = nh_level(p, PIN_ON);
#endif
    return off ? 0 : higher(p, s);
}

static double size(double volts) {
    return volts < 0 ? -volts : volts;
}

/* Asks to be called before anything can change: when a supply has gone half the way to the other one or to the least.
 */
static void watch(nh_part *p, const mux *s) {
    double first = nh_volts(p, PIN_VIN1), second = nh_volts(p, PIN_VIN2), least = nh_param(p, PARAM_LEAST);
    double way = size(first - second), more = size(first - least), other = size(second - least);
    way = more < way ? more : way;
    way = other < way ? other : way;
    way = way / 2 > NEAR ? way / 2 : NEAR;
    bool called = nh_call_when(p, PIN_VIN1, way);
    called = nh_call_when(p, PIN_VIN2, way) && called;
    nh_time look = called ? NH_NEVER : nh_now(p) + LOOK;
    nh_wake_at(p, s->next != s->taken && s->due < look ? s->due : look);
}

static void decide(nh_part *p, mux *s) {
    double first = nh_volts(p, PIN_VIN1), second = nh_volts(p, PIN_VIN2), least = nh_param(p, PARAM_LEAST);
    s->works = (first > second ? first : second) >= (s->works ? 0.95 * least : least);
    int want = s->works ? asked(p, s) : 0;
    if (want != s->next) {
        conduct(p, s->taken, false);
        s->taken = 0;
        s->next = want;
        bool empty = nh_volts(p, PIN_VOUT) < EMPTY;
        s->due = nh_now(p) + ticks(nh_param(p, empty ? PARAM_WAIT : PARAM_CHANGE));
    }
    if (s->next != s->taken && nh_now(p) >= s->due) {
        double ramp = nh_volts(p, PIN_VOUT) < EMPTY ? nh_param(p, PARAM_RAMP) : AT_ONCE;
        nh_tune(p, s->next == 1 ? ELEM_PASS_1_SOFT_START : ELEM_PASS_2_SOFT_START, ramp);
        conduct(p, s->next, true);
        s->taken = s->next;
    }
    nh_drive(p, PIN_ST, s->works && s->next != 1 ? NH_LOW : NH_Z);
    double amps = !s->works ? 0 : nh_param(p, s->next ? PARAM_QUIET : PARAM_REST_AMPS);
    nh_load(p, PIN_VIN1, first >= second ? amps : 0);
    nh_load(p, PIN_VIN2, first >= second ? 0 : amps);
    watch(p, s);
}

static void power(nh_part *p, void *state, bool on) {
    mux *s = state;
    *s = (mux){0};
    if (on)
        decide(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    decide(p, state);
}

static void wake(nh_part *p, void *state) {
    decide(p, state);
}

const nh_model power_mux = {
    .name = "power_mux",
    .state_size = sizeof(mux),
    .power = power,
    .edge = edge,
    .wake = wake,
};
