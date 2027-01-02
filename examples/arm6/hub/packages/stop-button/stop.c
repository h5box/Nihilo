#include "nh_model.h"

static void press(nh_part *p) {
    const bool up = nh_stimulus(p, STIM_PRESSED) < 0.5;
    nh_tune(p, ELEM_FIRST_CLOSED, up);
    nh_tune(p, ELEM_SECOND_CLOSED, up);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        press(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    press(p);
}

const nh_model stop_button = {.name = "stop button", .power = power, .stimulus = stimulus};
