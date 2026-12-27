/* A step-up converter with both switches inside, of which every number is a parameter: what the maker's table says and,
 * where it says nothing, the estimates that the package names. How it decides stands in model/boost. */
#include "model/step-down/names.h"

#include "model/boost/boost.h"

/* So far above its voltage it opens the way from the input. */
#define THROUGH 1.02

typedef struct step_up {
    boost_numbers numbers;
    boost_state control;
    nh_time start;      /* of the ramp that is on its way; 0: none */
    double volts, from; /* at FB: in the end, and when the ramp began */
} step_up;

/* The voltage that it wants grows with the time of its soft start, from what the output has when the first pulse comes:
 * with the limit of the current alone a small capacitor would be full long before, and too full. */
static void ramp(nh_part *p, step_up *s) {
    if (s->control.phase == BOOST_OFF || s->control.phase == BOOST_CHARGES) {
        s->start = 0;
        return;
    }
    if (s->start != s->control.start) {
        s->start = s->control.start;
        s->from = nh_volts(p, PIN_FB);
        /* What went through while the output was charged to the input is no load. */
        s->control.integral = 0;
    }
    double since = (double)(nh_now(p) - s->start) / (double)NH_S,
           share = since < s->numbers.rise ? since / s->numbers.rise : 1;
    double before = s->numbers.volts, now = s->from < s->volts ? s->from + (s->volts - s->from) * share : s->volts;
    /* An output that is still at the input is on its way, not above what it shall have. */
    s->numbers.through = share < 1 ? 1e3 : THROUGH;
    s->numbers.volts = now;
    s->numbers.rest *= now / before;
}

static void power(nh_part *p, void *state, bool on) {
    step_up *s = state;
    double most = nh_param(p, PARAM_MOST), volts = nh_param(p, PARAM_FEEDBACK), stop = nh_param(p, PARAM_STOP);
    s->numbers = (boost_numbers){
        .hertz = nh_param(p, PARAM_HERTZ),
        .volts = volts,
        /* 0: it leaves no pulses out. */
        .rest = volts * (nh_param(p, PARAM_SKIPS) > 0 ? 1.01 : 1e3),
        .pulses = 3,
        .through = THROUGH,
        .again = 0.97,
        .too_much = stop,
        .enough = stop - nh_param(p, PARAM_STOP_BACK),
        .gain = nh_param(p, PARAM_GAIN),
        .lag = nh_param(p, PARAM_LAG),
        .henries = nh_param(p, PARAM_COIL),
        .most = most,
        .shortest = nh_param(p, PARAM_SHORTEST),
        .least_off = nh_param(p, PARAM_LEAST_OFF),
        .charge_low = 0.1 * most,
        .charge_from = 0.4,
        .charge_more = 0.14 * most,
        .weak = 0.4 * nh_param(p, PARAM_LOWEST),
        .rise = nh_param(p, PARAM_RISE),
        .quiet_in = nh_param(p, PARAM_QUIET),
        .quiet_out = nh_param(p, PARAM_QUIET_OUT),
        .off = nh_param(p, PARAM_REST_AMPS),
        .transition = nh_param(p, PARAM_EDGE),
        .charge = nh_param(p, PARAM_CHARGE),
    };
    s->volts = volts;
    s->start = 0;
    boost_power(p, &s->numbers, &s->control, on);
}

static void wake(nh_part *p, void *state) {
    step_up *s = state;
    ramp(p, s);
    boost_wake(p, &s->numbers, &s->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    step_up *s = state;
    boost_edge(p, &s->numbers, &s->control, pin, high);
}

const nh_model step_up_model = {
    .name = "step-up",
    .state_size = sizeof(step_up),
    .power = power,
    .wake = wake,
    .edge = edge,
};
