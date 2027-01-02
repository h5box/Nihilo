/* A step-down converter of which every number is a parameter: what the maker's table says and, where it says nothing,
 * the estimates that the package names. How it decides stands in model/converter.
 *
 * STEP_DOWN_MODES is for a part that reads a divider at MODE once when its supply comes: rows of the share of
 * STEP_DOWN_SUPPLY at MODE, from the lowest, with the frequency and the limit of the low side that each stands for. It
 * reads STEP_DOWN_WAITS seconds after STEP_DOWN_SUPPLY has STEP_DOWN_READY volts, and starts then.
 *
 * PARAM_ON_LOW is for a part that a low EN switches on. One without such a pin runs as long as it has its supply.
 *
 * STEP_DOWN_DIODE, in step-down/diode.c, is for a part whose lower switch is a diode on the board. */
#ifdef STEP_DOWN_DIODE
#define CONVERTER_DIODE STEP_DOWN_DIODE
#endif

#include "model/step-down/names.h"
#if !defined PIN_EN
#define CONVERTER_ALWAYS
#elif defined PARAM_ON_LOW
#define CONVERTER_EN_LEVEL false
#endif
#if defined PIN_PG
#define CONVERTER_GOOD PIN_PG
#elif defined PIN_PGOOD
#define CONVERTER_GOOD PIN_PGOOD
#elif defined PIN_PWRGD
#define CONVERTER_GOOD PIN_PWRGD
#endif
#ifdef PARAM_SLOW
#ifdef PIN_SS_TR
#define CONVERTER_SS PIN_SS_TR
#else
#define CONVERTER_SS PIN_SS
#endif
#define CONVERTER_SS_OHMS 1e3
#define CONVERTER_SS_SHARE nh_param(p, PARAM_SLOW_SHARE)
#endif

/* The amplifier leaves its current to a network on the board, at one of these pins. */
#ifdef PARAM_COMP_AMPS
#if defined PIN_COMP
#define CONVERTER_COMP PIN_COMP
#elif defined PIN_ITH
#define CONVERTER_COMP PIN_ITH
#elif defined PIN_VC
#define CONVERTER_COMP PIN_VC
#endif
#endif

#include "model/converter/converter.h"

typedef struct step_down {
    converter_numbers numbers;
    converter_state control;
#ifdef PARAM_SET_OHMS
    bool paced; /* the resistor has been looked at */
#endif
#ifdef STEP_DOWN_MODES
    bool chosen;   /* MODE has been read */
    nh_time ready; /* when it will have been; 0: STEP_DOWN_SUPPLY is still too low */
#endif
} step_down;

#ifdef PARAM_SET_OHMS
/* Behind the pin of the resistor stands `timer`: this voltage behind PARAM_SET_OHMS. */
#define TIMER_VOLTS 0.5
/* A new frequency is a new circuit to the solver, so one that follows the output does so in steps. */
#define STEP 0.1

/* The table has one resistance and its frequency; the frequency goes with its inverse. A chip whose resistor sets how
 * long the high side is closed for a given input (PARAM_SET_VOLTS above 0) also goes with the output: the table counts
 * for that voltage there. */
static double paced(nh_part *p, const step_down *s) {
    double at = nh_volts(p, PIN_RT), slowest = nh_param(p, PARAM_SLOWEST), fastest = nh_param(p, PARAM_FASTEST);
    double least = 1e-3 * TIMER_VOLTS, most = 0.999 * TIMER_VOLTS;
    double hertz = at < least ? fastest : at > most ? slowest : nh_param(p, PARAM_HERTZ) * (TIMER_VOLTS - at) / at;
    double volts = nh_param(p, PARAM_SET_VOLTS);
    if (volts > 0)
        hertz *= s->control.against / volts;
    return converter_between(hertz, slowest, fastest);
}

/* True if a period of another length begins, which decides for itself. The loop is made for the frequency of the table:
 * that it becomes slower with it is an estimate, for as quick as before it would not be stable. */
static bool time_pulses(nh_part *p, step_down *s) {
    if (s->control.half || (s->paced && (nh_param(p, PARAM_SET_VOLTS) <= 0 || s->control.first)))
        return false;
    double wanted = paced(p, s), change = wanted / s->numbers.hertz;
    s->paced = true;
    if (change > 1 - STEP && change < 1 + STEP && (nh_param(p, PARAM_SET_VOLTS) > 0 || change == 1))
        return false;
    double share = wanted / nh_param(p, PARAM_HERTZ);
    share = share < 1 ? share : 1;
    s->numbers.hertz = wanted;
    s->numbers.gain = nh_param(p, PARAM_GAIN) * share;
    s->numbers.lag = nh_param(p, PARAM_LAG) / share;
    converter_paces(p, &s->numbers, &s->control);
    return true;
}
#endif

#ifdef STEP_DOWN_MODES
static void choose(nh_part *p, step_down *s) {
    static const double modes[][3] = STEP_DOWN_MODES;
    double share = nh_volts(p, PIN_MODE) / nh_volts(p, STEP_DOWN_SUPPLY);
    size_t n = 0;
    while (n + 1 < sizeof modes / sizeof *modes && share > (modes[n][0] + modes[n + 1][0]) / 2)
        n++;
    s->numbers.hertz = modes[n][1];
    s->numbers.most_after = modes[n][2];
    s->numbers.lag = nh_param(p, PARAM_LAG) * nh_param(p, PARAM_HERTZ) / modes[n][1];
    s->chosen = true;
    nh_tune(p, ELEM_STAGE_HERTZ, s->numbers.hertz);
}
#endif

static void power(nh_part *p, void *state, bool on) {
    step_down *s = state;
    s->numbers = (converter_numbers){
        .hertz = nh_param(p, PARAM_HERTZ),
        .every = 1,
        .volts = nh_param(p, PARAM_FEEDBACK),
        .gain = nh_param(p, PARAM_GAIN),
        .lag = nh_param(p, PARAM_LAG),
        .henries = nh_param(p, PARAM_COIL),
        .most = nh_param(p, PARAM_MOST),
        .most_after = nh_param(p, PARAM_MOST_AFTER),
        .least = nh_param(p, PARAM_LEAST),
        .pulses = 1,
        .rise = nh_param(p, PARAM_RISE),
        .patience = nh_param(p, PARAM_PATIENCE),
        .lost = 0.5,
        .grace = 1.5 * nh_param(p, PARAM_RISE),
        .rest = nh_param(p, PARAM_REST),
        .shortest = nh_param(p, PARAM_SHORTEST),
        .widest = nh_param(p, PARAM_WIDEST),
        .good = {nh_param(p, PARAM_GOOD_FALL), nh_param(p, PARAM_GOOD_RISE), 9, 10},
        .quiet = nh_param(p, PARAM_QUIET),
        .off = nh_param(p, PARAM_REST_AMPS),
        .transition = nh_param(p, PARAM_EDGE),
        .charge = nh_param(p, PARAM_CHARGE),
        .high = nh_param(p, PARAM_HIGH),
#ifndef CONVERTER_DIODE
        .low = nh_param(p, PARAM_LOW),
#endif
#ifdef CONVERTER_SS
        .slow = nh_param(p, PARAM_SLOW),
#endif
#ifdef CONVERTER_COMP
        .amplifier = nh_param(p, PARAM_COMP_GAIN),
        .amplifier_ohms = nh_param(p, PARAM_COMP_OHMS),
        .hurry = nh_param(p, PARAM_COMP_HURRY),
        .comp_low = nh_param(p, PARAM_COMP_LOW),
        .comp_none = nh_param(p, PARAM_COMP_NONE),
        .comp_amps = nh_param(p, PARAM_COMP_AMPS),
#endif
    };
#ifdef PARAM_SET_OHMS
    s->paced = false;
    nh_tune(p, ELEM_STAGE_HERTZ, s->numbers.hertz);
#endif
#ifdef STEP_DOWN_MODES
    s->chosen = false;
#endif
    converter_power(p, &s->numbers, &s->control, on);
#ifdef ELEM_DISCHARGE_CLOSED
    nh_tune(p, ELEM_DISCHARGE_CLOSED, on && nh_level(p, CONVERTER_EN) != CONVERTER_EN_LEVEL);
#endif
}

static void wake(nh_part *p, void *state) {
    step_down *s = state;
#ifdef STEP_DOWN_MODES
    if (!s->chosen) {
        bool ready = nh_volts(p, STEP_DOWN_SUPPLY) >= STEP_DOWN_READY;
        if (ready && s->ready > 0 && nh_now(p) >= s->ready) {
            choose(p, s);
            converter_begin(p, &s->numbers, &s->control);
            return;
        }
        nh_time wait = (nh_time)(STEP_DOWN_WAITS * (double)NH_S);
        if (!ready)
            s->ready = 0;
        else if (s->ready == 0)
            s->ready = nh_now(p) + wait;
        nh_wake_at(p, ready ? s->ready : nh_now(p) + wait / 8);
        return;
    }
#endif
#ifdef PARAM_SET_OHMS
    if (time_pulses(p, s))
        return;
#endif
    converter_wake(p, &s->numbers, &s->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    step_down *s = state;
    converter_edge(p, &s->numbers, &s->control, pin, high);
#ifdef ELEM_DISCHARGE_CLOSED
    if (pin == CONVERTER_EN)
        nh_tune(p, ELEM_DISCHARGE_CLOSED, high != CONVERTER_EN_LEVEL);
#endif
}

const nh_model step_down_model = {
    .name = "step-down",
    .state_size = sizeof(step_down),
    .power = power,
    .wake = wake,
    .edge = edge,
};
