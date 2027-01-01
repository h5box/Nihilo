/* A step-up converter whose way to the output is a diode on the board, with a network at COMP, of which every number is
 * a parameter: what the maker's table says and, where it says nothing, the estimates that the package names. How it
 * switches stands in model/boost/boost_diode.h, what COMP and the resistors around it do in comp.h. */
#include "model/step-down/names.h"

#include "pins.h"

#include "comp.h"

#include "model/boost/boost_diode.h"

typedef struct step_up {
    boost_numbers numbers;
    boost_state control;
    comp_state comp;
} step_up;

static void begin(nh_part *p, step_up *s) {
    comp_begin(p, &s->comp);
    nh_wake_at(p, s->comp.looks);
}

static void power(nh_part *p, void *state, bool on) {
    step_up *s = state;
    s->numbers = (boost_numbers){
        .hertz = nh_param(p, PARAM_HERTZ),
        .volts = nh_param(p, PARAM_FEEDBACK),
        .gain = 0,
        .lag = 1,
        .henries = nh_param(p, PARAM_COIL),
        .most = nh_param(p, PARAM_MOST),
        .least = nh_param(p, PARAM_LEAST),
        .widest = nh_param(p, PARAM_WIDEST),
        .rise = 0,
        .diode = 0.4,
        .too_much = nh_param(p, PARAM_STOP),
        .quiet = nh_param(p, PARAM_QUIET),
        .off = nh_param(p, PARAM_REST_AMPS),
        .transition = nh_param(p, PARAM_EDGE),
    };
    if (!on)
        return;
    comp_stop(p, &s->comp);
    boost_stop(p, &s->numbers, &s->control);
    if (nh_level(p, PIN_EN))
        begin(p, s);
}

static void wake(nh_part *p, void *state) {
    step_up *s = state;
    if (!s->comp.runs)
        return;
    if (!s->comp.set) {
        if (!comp_ready(p, &s->comp))
            return;
        s->numbers.hertz = s->comp.hertz;
        s->numbers.most = s->comp.most;
        boost_begin(p, &s->numbers, &s->control);
        return;
    }
    if (!s->control.looks) {
        double aim = comp_aim(p, &s->comp);
        double in = nh_volts(p, PIN_VIN), back = nh_volts(p, PIN_FB);
        /* As in boost_diode.h: before the first pulse the output is a diode below the input. */
        double high = s->control.ratio > 0 ? s->control.ratio * back + s->numbers.diode : in;
        comp_stage stage = {.in = in, .high = high, .henries = s->numbers.henries};
        s->numbers.volts = aim;
        s->control.integral = comp_asks(p, &s->comp, &stage, aim, back);
    }
    boost_wake(p, &s->numbers, &s->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    step_up *s = state;
    if (pin != PIN_EN || high == s->comp.runs)
        return;
    if (high) {
        begin(p, s);
        return;
    }
    comp_stop(p, &s->comp);
    boost_stop(p, &s->numbers, &s->control);
}

const nh_model step_up_model = {
    .name = "step-up-comp",
    .state_size = sizeof(step_up),
    .power = power,
    .wake = wake,
    .edge = edge,
};
