/* Which way round the two wires are soldered. */
#include "nh_model.h"

static void place(nh_part *p) {
    bool turned = nh_stimulus(p, STIM_TURNED) > 0.5;
    nh_tune(p, ELEM_RIGHT_P_CLOSED, !turned);
    nh_tune(p, ELEM_RIGHT_N_CLOSED, !turned);
    nh_tune(p, ELEM_WRONG_P_CLOSED, turned);
    nh_tune(p, ELEM_WRONG_N_CLOSED, turned);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        place(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    place(p);
}

const nh_model lp803448 = {.name = "lp803448", .power = power, .stimulus = stimulus};
