/* A load that is there or not. */
#include "nh_model.h"

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_tune(p, ELEM_CONTACT_CLOSED, nh_stimulus(p, STIM_ON) > 0.5);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_ON)
        nh_tune(p, ELEM_CONTACT_CLOSED, value > 0.5);
}
const nh_model heavy_load = {.name = "heavy load", .state_size = 1, .power = power, .stimulus = stimulus};
