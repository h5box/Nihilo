/* Two wires that touch each other or not. */
#include "nh_model.h"

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_tune(p, ELEM_SHORT_CLOSED, nh_stimulus(p, STIM_PINCHED) > 0.5);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_PINCHED)
        nh_tune(p, ELEM_SHORT_CLOSED, value > 0.5);
}
const nh_model pinched_cable = {.name = "pinched cable", .state_size = 1, .power = power, .stimulus = stimulus};
