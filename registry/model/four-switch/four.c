/* A converter that steps down and up with four switches, of which every number is a parameter: what the maker's table
 * says and, where it says nothing, the estimates that the package names. How it decides stands in model/buckboost. */
#include "model/step-down/names.h"

#include "model/buckboost/buckboost.h"

#if defined PIN_PG
#define GOOD PIN_PG
#elif defined PIN_PGOOD
#define GOOD PIN_PGOOD
#endif

typedef struct four_switch {
    buckboost_numbers numbers;
    buckboost_state control;
    bool good, saves;
} four_switch;

static void tell(nh_part *p, four_switch *s) {
#ifdef GOOD
    double share = nh_volts(p, PIN_FB) / s->numbers.volts;
    s->good = s->control.phase != BUCKBOOST_OFF && share > (s->good ? 0.9 : 0.93);
    nh_drive(p, GOOD, s->good ? NH_Z : NH_LOW);
#else
    (void)p;
    (void)s;
#endif
}

static void power(nh_part *p, void *state, bool on) {
    four_switch *s = state;
    double most = nh_param(p, PARAM_MOST), volts = nh_param(p, PARAM_FEEDBACK), edge = nh_param(p, PARAM_EDGE);
    if (!on)
        return;
    s->saves = nh_param(p, PARAM_SKIPS) > 0;
    s->numbers = (buckboost_numbers){
        .hertz = nh_param(p, PARAM_HERTZ),
        .volts = volts,
        .rest_low = 1.002 * volts,
        .rest_high = 1.012 * volts,
        .burst = 0.15 * most,
        .small = 0.04 * most,
        .back = 0.12 * most,
        .gain = nh_param(p, PARAM_GAIN),
        .lag = nh_param(p, PARAM_LAG),
        .henries = nh_param(p, PARAM_COIL),
        .most_down = most,
        .most_up = most,
        .clear = 1.3,
        .short_amps = 0.1 * most,
        .short_from = 0.01,
        .weak_amps = most,
        .weak_low = 0,
        .weak_from = 0.01,
        .rise = 0.9 * most / nh_param(p, PARAM_RISE),
        .too_much = nh_param(p, PARAM_STOP),
        .quiet_in = nh_param(p, PARAM_QUIET),
        .quiet_out = nh_param(p, PARAM_QUIET_OUT),
        .off = nh_param(p, PARAM_REST_AMPS),
        .gates = nh_param(p, PARAM_GATES),
        .transition_down = edge,
        .transition_up = edge,
    };
    s->good = false;
    buckboost_power(p, &s->numbers, &s->control, true, nh_level(p, PIN_EN));
    tell(p, s);
}

static void wake(nh_part *p, void *state) {
    four_switch *s = state;
    buckboost_wake(p, &s->numbers, &s->control, s->saves);
    tell(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    four_switch *s = state;
    if (pin != PIN_EN)
        return;
    buckboost_enable(p, &s->numbers, &s->control, high);
    tell(p, s);
}

const nh_model four_switch_model = {
    .name = "four-switch",
    .state_size = sizeof(four_switch),
    .power = power,
    .wake = wake,
    .edge = edge,
};
