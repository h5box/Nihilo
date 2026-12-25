/* All four resistors change by the same share, two up and two down: 2 mV/V are 0.002 of each. */
#include "nh_model.h"

#define OHMS 350.0

static void bend(nh_part *p, double load) {
    double share = 0.002 * load;
    nh_tune(p, ELEM_A_OHMS, OHMS * (1 - share));
    nh_tune(p, ELEM_B_OHMS, OHMS * (1 + share));
    nh_tune(p, ELEM_C_OHMS, OHMS * (1 + share));
    nh_tune(p, ELEM_D_OHMS, OHMS * (1 - share));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        bend(p, nh_stimulus(p, STIM_LOAD));
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_LOAD)
        bend(p, value);
}

const nh_model load_cell = {
    .power = power,
    .stimulus = stimulus,
};
