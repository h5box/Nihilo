#include "nh_model.h"

static void pull_wake(nh_part *p, void *state) {
    (void)state;
    nh_torque(p, PIN_OUT, nh_stimulus(p, STIM_TORQUE));
    nh_wake_at(p, nh_now(p) + 500 * NH_US);
}

static void pull_power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + 500 * NH_US);
}

const nh_model pull = {.name = "pull", .state_size = 1, .power = pull_power, .wake = pull_wake};
