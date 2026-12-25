/* The contact of an emergency stop: open as long as the button is down. */
#include "nh_model.h"

static void follow(nh_part *p, double pressed) {
    nh_tune(p, ELEM_CONTACT_CLOSED, pressed > 0.5 ? 0 : 1);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        follow(p, nh_stimulus(p, STIM_PRESSED));
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_PRESSED)
        follow(p, value);
}
const nh_model estop = {.name = "estop", .state_size = 1, .power = power, .stimulus = stimulus};
