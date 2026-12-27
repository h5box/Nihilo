/* A step-up converter whose way to the output is a diode on the board, of which every number is a parameter: what the
 * maker's table says and, where it says nothing, the estimates that the package names. How it decides stands in
 * model/boost/boost_diode.h. */
#include "model/step-down/names.h"

#include "model/boost/boost_diode.h"

typedef struct step_up {
    boost_numbers numbers;
    boost_state control;
} step_up;

static void power(nh_part *p, void *state, bool on) {
    step_up *s = state;
    s->numbers = (boost_numbers){
        .hertz = nh_param(p, PARAM_HERTZ),
        .volts = nh_param(p, PARAM_FEEDBACK),
        .gain = nh_param(p, PARAM_GAIN),
        .lag = nh_param(p, PARAM_LAG),
        .henries = nh_param(p, PARAM_COIL),
        .most = nh_param(p, PARAM_MOST),
        .least = nh_param(p, PARAM_LEAST),
        .widest = nh_param(p, PARAM_WIDEST),
        .rise = nh_param(p, PARAM_RISE),
        .diode = 0.4,
        .too_much = nh_param(p, PARAM_STOP),
        .quiet = nh_param(p, PARAM_QUIET),
        .off = nh_param(p, PARAM_REST_AMPS),
        .transition = nh_param(p, PARAM_EDGE),
    };
    boost_power(p, &s->numbers, &s->control, on);
}

static void wake(nh_part *p, void *state) {
    step_up *s = state;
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
