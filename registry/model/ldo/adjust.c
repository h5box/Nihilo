/* A regulator whose output two resistors at FB set. The circuit has an amplifier that holds FB at the element `ref`;
 * here `ref` is 0 V while the regulator is off, and rises to `reference` within `rise` when it goes on. Without a
 * supply or while its enable pin is low the element `go` is 0 V, which opens the pass transistor.
 *
 * Parameters: `reference`; `rise`, the time in which the output comes up, 0 for at once; `quiet` and `rest`, what the
 * element `self` takes from the input while it is on and off. */
#include "nh_model.h"

#if defined PIN_EN
#define ENABLE PIN_EN
#elif defined PIN_CE
#define ENABLE PIN_CE
#elif defined PIN_SHDN
#define ENABLE PIN_SHDN
#elif defined PIN_NSHDN
#define ENABLE PIN_NSHDN
#endif

enum { STEPS = 64 };

typedef struct adjust_state {
    bool on;
    int step; /* of STEPS, how far `ref` has come */
} adjust_state;

static void show(nh_part *p, adjust_state *s) {
    double share = s->on ? (double)s->step / STEPS : 0;
    nh_tune(p, ELEM_REF_VOLTS, share * nh_param(p, PARAM_REFERENCE));
    nh_tune(p, ELEM_GO_VOLTS, s->on ? 1 : 0);
    nh_tune(p, ELEM_SELF_AMPS, nh_param(p, s->on ? PARAM_QUIET : PARAM_REST));
#ifdef ELEM_DISCHARGE_CLOSED
    nh_tune(p, ELEM_DISCHARGE_CLOSED, !s->on);
#endif
    bool rises = s->on && s->step < STEPS;
    nh_wake_at(p, rises ? nh_now(p) + (nh_time)(nh_param(p, PARAM_RISE) / STEPS * NH_S) : NH_NEVER);
}

static void turn(nh_part *p, adjust_state *s, bool on) {
    if (on != s->on)
        s->step = nh_param(p, PARAM_RISE) > 0 ? 0 : STEPS;
    s->on = on;
    show(p, s);
}

static bool asked(nh_part *p) {
#ifdef ENABLE
    return nh_level(p, ENABLE);
#else
    (void)p;
    return true;
#endif
}

static void power(nh_part *p, void *state, bool on) {
    turn(p, state, on && asked(p));
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    turn(p, state, asked(p));
}

static void wake(nh_part *p, void *state) {
    adjust_state *s = state;
    if (s->step < STEPS)
        s->step++;
    show(p, s);
}

const nh_model ldo_adjust = {
    .name = "ldo_adjust",
    .state_size = sizeof(adjust_state),
    .power = power,
    .edge = edge,
    .wake = wake,
};
