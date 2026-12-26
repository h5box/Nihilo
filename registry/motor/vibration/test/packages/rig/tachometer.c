#include "nh_model.h"

#define TURN 6.283185307179586

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_tune(p, ELEM_SPEED_VOLTS, nh_speed(p, PIN_SHAFT) / TURN * 60 / 1000);
    nh_wake_at(p, nh_now(p) + 100 * NH_US);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model tachometer_model = {.name = "tachometer", .state_size = 1, .power = power, .wake = wake};
