/* YXC YSO110TR: a clock that is there 3 ms after the supply, unless OE is low. */
#include "nh_model.h"

typedef struct chip {
    bool on, runs;
} chip;

/* The sheet names a start-up time for the supply only: after OE it is taken to be the same. */
static void begin(nh_part *p, chip *c) {
    if (c->on && nh_level(p, PIN_OE))
        nh_wake_at(p, nh_now(p) + 3 * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    c->on = on;
    c->runs = false;
    nh_drive(p, PIN_OUT, NH_Z);
    begin(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->on || c->runs || !nh_level(p, PIN_OE))
        return;
    c->runs = true;
    nh_pwm(p, PIN_OUT, 40e6, 0.5);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_OE || !c->on)
        return;
    c->runs = false;
    nh_drive(p, PIN_OUT, NH_Z);
    if (high)
        begin(p, c);
}

const nh_model oscillator = {
    .name = "oscillator",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
