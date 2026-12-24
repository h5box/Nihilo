/* Shows the mean of the last half millisecond, so that a ripple does not blur it. */
#include "nh_model.h"

#define STEP (1003 * NH_NS)

typedef struct stage {
    double mean;
} stage;

static void wake(nh_part *p, void *state) {
    stage *c = state;
    double amps = nh_volts(p, PIN_INSIDE) / 10;
    c->mean += (amps - c->mean) * (double)STEP / (500.0 * NH_US);
    nh_tune(p, ELEM_AMPS_VOLTS, c->mean);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model stage_model = {.name = "stage", .state_size = sizeof(stage), .power = power, .wake = wake};
