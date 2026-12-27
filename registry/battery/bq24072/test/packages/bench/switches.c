#include "nh_model.h"

static void turn(nh_part *p) {
    nh_tune(p, ELEM_S1_VOLTS, nh_stimulus(p, STIM_EN1) > 0.5 ? 3.3 : 0);
    nh_tune(p, ELEM_S2_VOLTS, nh_stimulus(p, STIM_EN2) > 0.5 ? 3.3 : 0);
    nh_tune(p, ELEM_S3_VOLTS, nh_stimulus(p, STIM_CE) > 0.5 ? 3.3 : 0);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        turn(p);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    turn(p);
}

const nh_model switches = {.name = "switches", .state_size = 0, .power = power, .stimulus = stimulus};
