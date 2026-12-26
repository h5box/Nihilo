/* A transistor that a pin called ON opens slowly and shuts at once. The switch `hold` keeps its
 * gate down, closed without the model too, and `qod` empties the output while it is off. */
#include "nh_model.h"

#define CHARGE_AMPS 1.66e-6
#define RUN_AMPS 8.7e-6 /* with the current above until the gate is up */
#define SHUTDOWN_AMPS 0.5e-6

static void follow(nh_part *p) {
    bool on = nh_level(p, PIN_ON);
    nh_tune(p, ELEM_HOLD_CLOSED, !on);
    nh_tune(p, ELEM_QOD_CLOSED, !on);
    nh_tune(p, ELEM_CHARGE_AMPS, on ? CHARGE_AMPS : 0);
    nh_tune(p, ELEM_SELF_AMPS, on ? RUN_AMPS : SHUTDOWN_AMPS);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        follow(p);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)pin, (void)high;
    follow(p);
}

const nh_model loadswitch = {
    .name = "loadswitch",
    .power = power,
    .edge = edge,
};
