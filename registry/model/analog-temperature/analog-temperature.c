/* A chip whose voltage follows its temperature: straight between the points of its table, and on in the same direction
 * beyond the last. The part has an output VOUT or OUT, an element `level` that is a supply there, the stimuli
 * `temperature` and `deviation`, the degrees by which this piece reads too much, and the params
 *
 *   points           how many of the pairs below there are, from the coldest on
 *   t1 v1 .. t8 v8   degrees and volts
 *   starts takes     time from the supply to the first voltage, current that it takes
 *
 * One that an input nSHUTDOWN or T_ON switches off has a switch `joins` besides, between `level` and its output, and
 * the param `rests`, the current that it takes while that is low.
 */
#include "nh_model.h"
#include <math.h>

#if defined(PIN_VDD)
#define PIN_SUPPLY PIN_VDD
#elif defined(PIN_VCC)
#define PIN_SUPPLY PIN_VCC
#elif defined(PIN_VS)
#define PIN_SUPPLY PIN_VS
#elif defined(PIN_PVS)
#define PIN_SUPPLY PIN_PVS
#elif defined(PIN_VP)
#define PIN_SUPPLY PIN_VP
#else
#define PIN_SUPPLY PIN_VIN
#endif

#if defined(PIN_NSHUTDOWN)
#define PIN_ENABLE PIN_NSHUTDOWN
#elif defined(PIN_T_ON)
#define PIN_ENABLE PIN_T_ON
#endif

/* Air and board take seconds to get warmer. */
#define LOOK (1 * NH_MS)

typedef struct thermometer {
    bool runs;
} thermometer;

static const int DEGREES[] = {PARAM_T1, PARAM_T2, PARAM_T3, PARAM_T4, PARAM_T5, PARAM_T6, PARAM_T7, PARAM_T8};
static const int VOLTS[] = {PARAM_V1, PARAM_V2, PARAM_V3, PARAM_V4, PARAM_V5, PARAM_V6, PARAM_V7, PARAM_V8};

static double at(nh_part *p, double celsius) {
    int last = (int)nh_param(p, PARAM_POINTS) - 1, i = 1;
    while (i < last && celsius > nh_param(p, DEGREES[i]))
        i++;
    double t0 = nh_param(p, DEGREES[i - 1]), t1 = nh_param(p, DEGREES[i]);
    double v0 = nh_param(p, VOLTS[i - 1]), v1 = nh_param(p, VOLTS[i]);
    return v0 + (v1 - v0) * (celsius - t0) / (t1 - t0);
}

static void follow(nh_part *p) {
    double volts = at(p, nh_stimulus(p, STIM_TEMPERATURE) + nh_stimulus(p, STIM_DEVIATION));
    nh_tune(p, ELEM_LEVEL_VOLTS, fmin(fmax(volts, 0.0), nh_volts(p, PIN_SUPPLY)));
}

static void begin(nh_part *p) {
    nh_load(p, PIN_SUPPLY, nh_param(p, PARAM_TAKES));
    nh_wake_at(p, nh_now(p) + (nh_time)(nh_param(p, PARAM_STARTS) * 1e9) * NH_NS);
}

#ifdef PIN_ENABLE
static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin != PIN_ENABLE)
        return;
    ((thermometer *)state)->runs = false;
    nh_tune(p, ELEM_LEVEL_VOLTS, 0);
    nh_tune(p, ELEM_JOINS_CLOSED, high);
    if (high)
        begin(p);
    else
        nh_load(p, PIN_SUPPLY, nh_param(p, PARAM_RESTS));
}
#endif

static void power(nh_part *p, void *state, bool on) {
    ((thermometer *)state)->runs = false;
    nh_tune(p, ELEM_LEVEL_VOLTS, 0);
    if (!on)
        return;
#ifdef PIN_ENABLE
    edge(p, state, PIN_ENABLE, nh_level(p, PIN_ENABLE));
#else
    begin(p);
#endif
}

static void wake(nh_part *p, void *state) {
#ifdef PIN_ENABLE
    if (!nh_level(p, PIN_ENABLE))
        return;
#endif
    ((thermometer *)state)->runs = true;
    follow(p);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    if (((thermometer *)state)->runs)
        follow(p);
}

const nh_model analog_temperature_model = {
    .name = "analog-temperature",
    .state_size = sizeof(thermometer),
    .power = power,
#ifdef PIN_ENABLE
    .edge = edge,
#endif
    .wake = wake,
    .stimulus = stimulus,
};
