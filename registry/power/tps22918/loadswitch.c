/* A transistor that a pin called ON opens slowly and shuts at once. The switch `hold` keeps its
 * gate down, closed without the model too, and `qod` empties the output while it is off. */
#include "nh_model.h"

static void follow(nh_part *p) {
    bool on = nh_level(p, PIN_ON);
    nh_tune(p, ELEM_HOLD_CLOSED, !on);
    nh_tune(p, ELEM_QOD_CLOSED, !on);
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
