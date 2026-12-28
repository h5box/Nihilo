/* pack.c - closes the way back into the cells, or leaves it to the diode. */
#include "nh_model.h"

static void apply(nh_part *p) {
    nh_tune(p, ELEM_GATE_CLOSED, nh_stimulus(p, STIM_TAKES) >= 0.5 ? 1 : 0);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        apply(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)value;
    if (index == STIM_TAKES)
        apply(p);
}

const nh_model pack = {.name = "pack", .state_size = 1, .power = power, .stimulus = stimulus};
