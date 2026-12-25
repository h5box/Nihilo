/* A cable that can be pulled out or have a broken wire. */
#include "nh_model.h"

static void follow(nh_part *p) {
    bool in = nh_stimulus(p, STIM_CONNECTED) > 0.5;
    nh_tune(p, ELEM_VCC_CLOSED, in && nh_stimulus(p, STIM_SUPPLY) > 0.5);
    nh_tune(p, ELEM_SIG_CLOSED, in && nh_stimulus(p, STIM_DATA) > 0.5);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        follow(p);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    (void)value;
    follow(p);
}
const nh_model servo_cable = {.name = "servo cable", .state_size = 1, .power = power, .stimulus = stimulus};
