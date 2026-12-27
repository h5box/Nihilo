/* The wires between the cells and the board: which joint is closed, and into which hole each wire went. */
#include "nh_model.h"

static bool is(nh_part *p, int index) {
    return nh_stimulus(p, index) >= 0.5;
}

static void solder(nh_part *p) {
    bool swapped = is(p, STIM_SWAPPED), crossed = is(p, STIM_CROSSED);
    bool plus = is(p, STIM_PLUS), minus = is(p, STIM_MINUS), tap2 = is(p, STIM_TAP2), tap1 = is(p, STIM_TAP1);
    nh_tune(p, ELEM_PP_CLOSED, plus && !swapped);
    nh_tune(p, ELEM_PM_CLOSED, plus && swapped);
    nh_tune(p, ELEM_MM_CLOSED, minus && !swapped);
    nh_tune(p, ELEM_MP_CLOSED, minus && swapped);
    nh_tune(p, ELEM_T22_CLOSED, tap2 && !crossed);
    nh_tune(p, ELEM_T21_CLOSED, tap2 && crossed);
    nh_tune(p, ELEM_T11_CLOSED, tap1 && !crossed);
    nh_tune(p, ELEM_T12_CLOSED, tap1 && crossed);
    int drop = (int)(nh_stimulus(p, STIM_DROP) + 0.5);
    nh_tune(p, ELEM_MINUSES_CLOSED, drop == 1);
    nh_tune(p, ELEM_PLUSES_CLOSED, drop == 2);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        solder(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    solder(p);
}

const nh_model pack_leads = {
    .name = "pack_leads",
    .power = power,
    .stimulus = stimulus,
};
