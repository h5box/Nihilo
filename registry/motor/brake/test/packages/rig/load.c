#include "nh_model.h"

#define STEP (10 * NH_US)

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_inertia(p, PIN_SHAFT, nh_stimulus(p, STIM_KGM2));
    nh_torque(p, PIN_SHAFT, -nh_stimulus(p, STIM_NM));
    nh_tune(p, ELEM_SPEED_VOLTS, nh_speed(p, PIN_SHAFT) / 10);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model load_model = {.name = "load", .state_size = 1, .power = power, .wake = wake};
