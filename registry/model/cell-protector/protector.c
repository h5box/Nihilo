/* A protector of one or two cells in series whose two transistors stand outside. OD, or DOUT, opens the one through
 * which the cells are discharged, OC, or COUT, the one through which they are charged; the current makes the voltage at
 * CS, or V-, across both. All counts from the lower end of the cells.
 *
 * Parameters: `full`, `full_over`, `full_late` and the same of `empty`, of the highest and of the lowest cell: where it
 * opens, where it closes again, and how long that has to last; `current` and `current_late`, `short` and `short_late`,
 * volts at CS while it is discharged; `charging` and `charging_late`, volts below ground while it is charged, 0: it
 * does not look. `quiet` and `asleep`, what it takes. `*_spread`: how far `deviation` moves these.
 *
 * Elements: the switches od_up, od_down, oc_up, oc_down; `back`, which pulls CS to ground after too large a current;
 * `up`, which pulls it to the supply while the cells are empty; and the load `self`. Empty, it sleeps until a charger
 * has CS more than AWAKE below the supply. */
#include "nh_model.h"

#if defined PIN_VCC
#define TOP PIN_VCC
#elif defined PIN_VDD
#define TOP PIN_VDD
#else
#define TOP PIN_BAT
#endif
#if defined PIN_GND
#define LOW PIN_GND
#else
#define LOW PIN_VSS
#endif
#if defined PIN_CS
#define SENSE PIN_CS
#elif defined PIN_VM
#define SENSE PIN_VM
#else
#define SENSE PIN_VN
#endif

#define STEP (100 * NH_US)
#define AWAKE 1.0

enum { FULL, EMPTY, CURRENT, SHORT, CHARGING, WHAT };

typedef struct guard {
    bool open[WHAT];
    nh_time since[WHAT]; /* NH_NEVER: it is not seen */
} guard;

typedef struct seen {
    double high, low, sense, supply; /* cells, CS, both of them together */
} seen;

static void show(nh_part *p, const guard *g) {
    bool discharge = !g->open[EMPTY] && !g->open[CURRENT], charge = !g->open[FULL] && !g->open[CHARGING];
    nh_tune(p, ELEM_OD_UP_CLOSED, discharge);
    nh_tune(p, ELEM_OD_DOWN_CLOSED, !discharge);
    nh_tune(p, ELEM_OC_UP_CLOSED, charge);
    nh_tune(p, ELEM_OC_DOWN_CLOSED, !charge);
    nh_tune(p, ELEM_BACK_CLOSED, g->open[CURRENT]);
    nh_tune(p, ELEM_UP_CLOSED, g->open[EMPTY]);
    nh_tune(p, ELEM_SELF_AMPS, nh_param(p, g->open[EMPTY] ? PARAM_ASLEEP : PARAM_QUIET));
}

static seen look(nh_part *p) {
    double low = nh_volts(p, LOW), all = nh_volts(p, TOP) - low;
    seen s = {.high = all, .low = all, .sense = nh_volts(p, SENSE) - low, .supply = all};
#ifdef PIN_VC
    double first = nh_volts(p, PIN_VC) - low, second = all - first;
    s.high = first > second ? first : second;
    s.low = first > second ? second : first;
#endif
    return s;
}

static double least(double a, double b) {
    return a < b ? a : b;
}

static double apart(double a, double b) {
    return a < b ? b - a : a - b;
}

/* Whether somebody else says when a voltage has gone half the way to where one of these begins. */
static bool can_rest(nh_part *p, const guard *g, seen s) {
    double more = nh_stimulus(p, STIM_DEVIATION), full_more = nh_param(p, PARAM_FULL_SPREAD) * more,
           empty_more = nh_param(p, PARAM_EMPTY_SPREAD) * more, charging = nh_param(p, PARAM_CHARGING);
    double way = least(apart(s.high, nh_param(p, g->open[FULL] ? PARAM_FULL_OVER : PARAM_FULL) + full_more),
                       apart(s.low, nh_param(p, g->open[EMPTY] ? PARAM_EMPTY_OVER : PARAM_EMPTY) + empty_more));
    way = least(way, apart(s.sense, nh_param(p, PARAM_CURRENT) + nh_param(p, PARAM_CURRENT_SPREAD) * more));
    way = least(way, apart(s.sense, nh_param(p, PARAM_SHORT)));
    if (charging > 0)
        way = least(way, apart(s.sense, -charging));
    if (g->open[EMPTY])
        way = least(way, apart(s.supply - s.sense, AWAKE));
    /* Up to three pins make one of the voltages, and each may move. */
    way /= 4;
    bool all = nh_call_when(p, TOP, way) && nh_call_when(p, SENSE, way) && nh_call_when(p, LOW, way);
#ifdef PIN_VC
    all = all && nh_call_when(p, PIN_VC, way);
#endif
    return all;
}

static void power(nh_part *p, void *state, bool on) {
    guard *g = state;
    if (!on)
        return;
    *g = (guard){0};
    for (int i = 0; i < WHAT; i++)
        g->since[i] = NH_NEVER;
    show(p, g);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void wake(nh_part *p, void *state) {
    guard *g = state;
    seen s = look(p);
    nh_time now = nh_now(p), next = NH_NEVER;
    double more = nh_stimulus(p, STIM_DEVIATION), full_more = nh_param(p, PARAM_FULL_SPREAD) * more,
           empty_more = nh_param(p, PARAM_EMPTY_SPREAD) * more,
           limit = nh_param(p, PARAM_CURRENT) + nh_param(p, PARAM_CURRENT_SPREAD) * more,
           charging = nh_param(p, PARAM_CHARGING);
    /* Empty, it looks at no current; and full, a load goes through a diode, which is no overcurrent. */
    bool looks = !g->open[EMPTY];
    const bool beyond[WHAT] = {
        [FULL] = s.high > nh_param(p, PARAM_FULL) + full_more,
        [EMPTY] = s.low < nh_param(p, PARAM_EMPTY) + empty_more,
        [CURRENT] = looks && !g->open[FULL] && s.sense > limit,
        [SHORT] = looks && s.sense > nh_param(p, PARAM_SHORT),
        [CHARGING] = looks && charging > 0 && s.sense < -charging,
    };
    const double late[WHAT] = {
        [FULL] = nh_param(p, PARAM_FULL_LATE),         [EMPTY] = nh_param(p, PARAM_EMPTY_LATE),
        [CURRENT] = nh_param(p, PARAM_CURRENT_LATE),   [SHORT] = nh_param(p, PARAM_SHORT_LATE),
        [CHARGING] = nh_param(p, PARAM_CHARGING_LATE),
    };
    bool before[WHAT], changed = false;
    for (int i = 0; i < WHAT; i++) {
        before[i] = g->open[i];
        if (!beyond[i]) {
            g->since[i] = NH_NEVER;
            continue;
        }
        if (g->since[i] == NH_NEVER)
            g->since[i] = now;
        nh_time due = g->since[i] + (nh_time)(late[i] * (double)NH_S);
        if (now >= due)
            g->open[i == SHORT ? CURRENT : i] = true;
        else if (due < next)
            next = due;
    }
    if (s.high < nh_param(p, PARAM_FULL_OVER) + full_more)
        g->open[FULL] = false;
    if (s.low > nh_param(p, PARAM_EMPTY_OVER) + empty_more && s.supply - s.sense > AWAKE)
        g->open[EMPTY] = false;
    if (s.sense < limit)
        g->open[CURRENT] = false;
    if (s.sense > -charging)
        g->open[CHARGING] = false;
    for (int i = 0; i < WHAT; i++)
        changed = changed || before[i] != g->open[i];
    if (changed)
        show(p, g);
    /* While one of them lasts it is looked at again and again, for it may end. */
    nh_time soon = now + STEP;
    if (next != NH_NEVER)
        nh_wake_at(p, next < soon ? next : soon);
    else
        nh_wake_at(p, !changed && can_rest(p, g, s) ? NH_NEVER : soon);
}

/* The deviation has changed. */
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    nh_wake_at(p, nh_now(p));
}

const nh_model cell_protector = {
    .name = "cell-protector",
    .state_size = sizeof(guard),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
