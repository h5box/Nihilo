#include "nh_model.h"

#define STEP (20 * NH_US)
#define STIFF 1.0 /* Nm per rad/s */

static void wake(nh_part *p, void *state) {
    (void)state;
    bool rated = nh_stimulus(p, STIM_RATED) > 0.5;
    double left = nh_stimulus(p, STIM_LEFT), right = nh_stimulus(p, STIM_RIGHT);
    /* Of a friction that hangs on the speed the runtime takes care itself, however stiff it is. */
    nh_friction(p, PIN_LEFT, 0, rated ? STIFF : 0);
    nh_friction(p, PIN_RIGHT, 0, rated ? STIFF : 0);
    nh_torque(p, PIN_LEFT, rated ? STIFF * nh_stimulus(p, STIM_LEFT_RATE) : left);
    nh_torque(p, PIN_RIGHT, rated ? STIFF * nh_stimulus(p, STIM_RIGHT_RATE) : right);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (on) {
        nh_inertia(p, PIN_LEFT, 1e-9);
        nh_inertia(p, PIN_RIGHT, 1e-9);
        wake(p, state);
    }
}

const nh_model drives = {.name = "drives", .state_size = 1, .power = power, .wake = wake};
