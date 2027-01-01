#include "nh_model.h"

#define FULL_STEP 0.031415926535897934 /* 1.8 degrees */
#define STEP (50 * NH_US)

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_torque(p, PIN_SHAFT, -nh_stimulus(p, STIM_NM));
    nh_tune(p, ELEM_PLACE_VOLTS, nh_angle(p, PIN_SHAFT) / FULL_STEP);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model shaft_model = {.name = "shaft", .state_size = 1, .power = power, .wake = wake};
