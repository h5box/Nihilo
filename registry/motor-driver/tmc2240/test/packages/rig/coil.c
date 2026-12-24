/* Shows the mean of the last half millisecond, so that a ripple does not blur it. */
#include "nh_model.h"

#define STEP (1003 * NH_NS)

typedef struct coil {
    double mean;
} coil;

static void wake(nh_part *p, void *state) {
    coil *c = state;
    double amps = (nh_volts(p, PIN_INSIDE) - nh_volts(p, PIN_N)) / nh_stimulus(p, STIM_OHMS);
    c->mean += (amps - c->mean) * (double)STEP / (500.0 * NH_US);
    nh_tune(p, ELEM_AMPS_VOLTS, c->mean);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model coil_model = {.name = "coil", .state_size = sizeof(coil), .power = power, .wake = wake};
