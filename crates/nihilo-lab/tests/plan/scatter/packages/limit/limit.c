#include "nh_model.h"

#define PROBE 10e-6 /* A, whatever the element `probe` of this piece has */

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + NH_MS);
}

static void wake(nh_part *p, void *state) {
    (void)state;
    double ohms = nh_volts(p, PIN_SET) / PROBE;
    if (ohms < 9e3)
        nh_fault(p, "%.0f ohm at SET set no limit", ohms);
    nh_tune(p, ELEM_PASS_CLOSED, 1);
}

const nh_model limit_switch = {.name = "limit_switch", .power = power, .wake = wake};
