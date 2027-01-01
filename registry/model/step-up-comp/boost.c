/* A step-up converter with both switches inside and a network at COMP, of which every number is a parameter: what the
 * maker's table says and, where it says nothing, the estimates that the package names. How it switches stands in
 * model/boost, what COMP and the resistors around it do in comp.h. The output is not cut off from the input while it is
 * off: the package has the diode of the upper switch beside it. */
#include "model/step-down/names.h"

#include "pins.h"

#include "comp.h"

#include "model/boost/boost.h"

/* So far above its voltage it opens the way from the input. */
#define THROUGH 1.02
/* And so far above it pulses are left out. */
#define RESTS 1.01

typedef struct step_up {
    boost_numbers numbers;
    boost_state control;
    comp_state comp;
} step_up;

static void stop(nh_part *p, step_up *s) {
    comp_stop(p, &s->comp);
    boost_stop(p, &s->numbers, &s->control);
}

static void begin(nh_part *p, step_up *s) {
    comp_begin(p, &s->comp);
    nh_wake_at(p, s->comp.looks);
}

static void power(nh_part *p, void *state, bool on) {
    step_up *s = state;
    double most = nh_param(p, PARAM_MOST), volts = nh_param(p, PARAM_FEEDBACK), over = nh_param(p, PARAM_STOP);
    s->numbers = (boost_numbers){
        .hertz = nh_param(p, PARAM_HERTZ),
        .volts = volts,
        .rest = volts * RESTS,
        .pulses = 3,
        .through = THROUGH,
        .again = 0.97,
        .too_much = over,
        .enough = over - nh_param(p, PARAM_STOP_BACK),
        .gain = 0,
        .lag = 1,
        .henries = nh_param(p, PARAM_COIL),
        .most = most,
        .shortest = nh_param(p, PARAM_SHORTEST),
        .least_off = nh_param(p, PARAM_LEAST_OFF),
        .charge_low = 0.1 * most,
        .charge_from = 0.4,
        .charge_more = 0.14 * most,
        .weak = 0.4 * nh_param(p, PARAM_LOWEST),
        .rise = 0,
        .quiet_in = nh_param(p, PARAM_QUIET),
        .quiet_out = nh_param(p, PARAM_QUIET_OUT),
        .off = nh_param(p, PARAM_REST_AMPS),
        .transition = nh_param(p, PARAM_EDGE),
        .charge = nh_param(p, PARAM_CHARGE),
    };
    if (!on)
        return;
    s->control = (boost_state){.drawn = -1, .ohms = -1};
    stop(p, s);
    if (nh_level(p, PIN_EN))
        begin(p, s);
}

static void wake(nh_part *p, void *state) {
    step_up *s = state;
    if (!s->comp.runs) {
        boost_wake(p, &s->numbers, &s->control);
        return;
    }
    if (!s->comp.set) {
        if (!comp_ready(p, &s->comp))
            return;
        s->numbers.hertz = s->comp.hertz;
        boost_begin(p, &s->numbers, &s->control);
        return;
    }
    double in = nh_volts(p, PIN_VIN), out = nh_volts(p, PIN_VOUT), aim = comp_aim(p, &s->comp);
    double ripple = out > in ? in * (1 - in / out) / (s->numbers.henries * s->numbers.hertz) : 0;
    comp_stage stage = {.in = in, .high = out, .henries = s->numbers.henries};
    bool rises = comp_rises(p, &s->comp);
    /* COMP asks for the peak, and what model/boost steers is the mean. */
    double peak = comp_asks(p, &s->comp, &stage, aim, nh_volts(p, PIN_FB)), mean = peak - ripple / 2;
    s->numbers.volts = aim;
    s->numbers.rest = aim * RESTS;
    /* An output that is still at the input is on its way, not above what it shall have. */
    s->numbers.through = rises ? 1e9 : THROUGH;
    s->numbers.most = s->comp.most > ripple ? s->comp.most - ripple : 0;
    s->control.integral = mean > 0 ? mean : 0;
    /* COMP moves while FB does not, so it looks in every period while it switches. */
    s->control.calm = 0;
    boost_wake(p, &s->numbers, &s->control);
    if (s->control.slept && (rises || s->comp.held >= 0)) {
        s->control.slept = false;
        boost_next(p, &s->numbers);
    }
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    step_up *s = state;
    if (pin != PIN_EN || high == s->comp.runs)
        return;
    if (high)
        begin(p, s);
    else
        stop(p, s);
}

const nh_model step_up_model = {
    .name = "step-up-comp",
    .state_size = sizeof(step_up),
    .power = power,
    .wake = wake,
    .edge = edge,
};
