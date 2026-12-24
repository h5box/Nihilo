#include "nh_model.h"

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_PRESSED)
        nh_tune(p, ELEM_NC_CLOSED, value < 0.5);
}

const nh_model nc_model = {.name = "nc", .stimulus = stimulus};
