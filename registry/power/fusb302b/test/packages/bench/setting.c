#include "nh_model.h"

static void turn(nh_part *p) {
    double kiloohms = nh_stimulus(p, STIM_KILOOHMS);
    nh_tune(p, ELEM_R_OHMS, kiloohms > 0.001 ? kiloohms * 1e3 : 1);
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

const nh_model setting = {.name = "setting", .state_size = 0, .power = power, .stimulus = stimulus};
