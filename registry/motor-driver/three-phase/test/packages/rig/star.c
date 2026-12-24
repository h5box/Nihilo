/* Shows the mean of the last half millisecond, so that a ripple does not blur it. */
#include "nh_model.h"

#define STEP (5003 * NH_NS)

typedef struct star {
    double mean[3];
} star;

static void wake(nh_part *p, void *state) {
    static const int SHOWN[3] = {ELEM_AA_VOLTS, ELEM_AB_VOLTS, ELEM_AC_VOLTS};
    star *s = state;
    double ohms = nh_stimulus(p, STIM_TRIPLE);
    double ab = (nh_volts(p, PIN_IAB) - nh_volts(p, PIN_B)) / ohms;
    double bc = (nh_volts(p, PIN_IBC) - nh_volts(p, PIN_C)) / ohms;
    double ca = (nh_volts(p, PIN_ICA) - nh_volts(p, PIN_A)) / ohms;
    double amps[3] = {ab - ca, bc - ab, ca - bc};
    for (int k = 0; k < 3; k++) {
        s->mean[k] += (amps[k] - s->mean[k]) * (double)STEP / (500.0 * NH_US);
        nh_tune(p, SHOWN[k], s->mean[k]);
    }
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model star_model = {.name = "star", .state_size = sizeof(star), .power = power, .wake = wake};
