/* The IP5306 as it is, but in a hurry, and with a meter on what it counts. */
#define LIGHT_TIME (8 * NH_MS)
#include "battery/ip5306/bank.c"

static void look(nh_part *p, void *state) {
    chip *c = state;
    double before = c->mean;
    wake(p, state);
    if (c->mean != before)
        nh_tune(p, ELEM_COUNT_VOLTS, c->mean);
}

const nh_model counted = {
    .name = "counted",
    .state_size = sizeof(chip),
    .power = power,
    .wake = look,
    .edge = edge,
};
