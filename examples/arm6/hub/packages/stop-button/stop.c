#include "nh_model.h"

static void press(nh_part *p) {
    nh_tune(p, ELEM_S_CLOSED, nh_stimulus(p, STIM_PRESSED) < 0.5);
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
