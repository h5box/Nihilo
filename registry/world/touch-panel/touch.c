/* Two foils and a finger. Behind the ends of a foil lies the same resistance as in it, so nothing
 * here knows where the wires go. */
#include "nh_model.h"

/* No part of a foil is a short. */
#define LEAST 1.0

static double share(double x) {
    return x < 0 ? 0 : x > 1 ? 1 : x;
}
static void look(nh_part *p) {
    double x = share(nh_stimulus(p, STIM_X)), y = share(nh_stimulus(p, STIM_Y));
    double across = nh_param(p, PARAM_ACROSS), along = nh_param(p, PARAM_ALONG);
    nh_tune(p, ELEM_X_LOW_OHMS, LEAST + x * across);
    nh_tune(p, ELEM_X_HIGH_OHMS, LEAST + (1 - x) * across);
    nh_tune(p, ELEM_Y_LOW_OHMS, LEAST + y * along);
    nh_tune(p, ELEM_Y_HIGH_OHMS, LEAST + (1 - y) * along);
    double contact = nh_stimulus(p, STIM_CONTACT);
    nh_tune(p, ELEM_FINGER_RON, contact > LEAST ? contact : LEAST);
    nh_tune(p, ELEM_FINGER_CLOSED, nh_stimulus(p, STIM_TOUCHED) >= 0.5);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        look(p);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    (void)value;
    look(p);
}

const nh_model touch_panel = {.name = "touch_panel", .power = power, .stimulus = stimulus};
