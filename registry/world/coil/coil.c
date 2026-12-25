/* Shows the mean of the last half millisecond, so that the chopping of the bridge does not blur it. */
#include "nh_model.h"

#define STEP (1003 * NH_NS)

typedef struct magnet {
    double mean;
} magnet;

static void wake(nh_part *p, void *state) {
    magnet *v = state;
    double volts = nh_volts(p, PIN_MID) - nh_volts(p, PIN_N);
    v->mean += (volts - v->mean) * (double)STEP / (500.0 * NH_US);
    nh_tune(p, ELEM_SEEN_VOLTS, v->mean);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model coil = {.name = "coil", .state_size = sizeof(magnet), .power = power, .wake = wake};
