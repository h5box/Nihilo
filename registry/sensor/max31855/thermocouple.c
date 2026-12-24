/* 41.276 uV for each kelvin between its ends, the straight line for which the MAX31855K is made. */
#include "nh_model.h"

static void show(nh_part *p) {
    nh_tune(p, ELEM_WIRES_VOLTS, 41.276e-6 * (nh_stimulus(p, STIM_CELSIUS) - nh_ambient(p)));
    nh_tune(p, ELEM_PLUG_CLOSED, nh_stimulus(p, STIM_CONNECTED) >= 0.5);
    nh_wake_at(p, nh_now(p) + 10 * NH_MS); /* the air beside its cold end may change */
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        show(p);
}
static void wake(nh_part *p, void *state) {
    (void)state;
    show(p);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    (void)value;
    show(p);
}

const nh_model thermocouple = {.name = "thermocouple", .power = power, .wake = wake, .stimulus = stimulus};
