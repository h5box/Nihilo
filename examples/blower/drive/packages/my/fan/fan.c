/* fan.c - torque k w |w| against a shaft, and what drives it from outside, renewed every 50 us. Something in the blades
 * is friction that holds. */
#include "nh_model.h"

#include <math.h>

#define STEP (50 * NH_US)

static void grip(nh_part *p) {
    nh_friction(p, PIN_SHAFT, nh_stimulus(p, STIM_JAMMED) >= 0.5 ? nh_param(p, PARAM_HOLD) : 0, 0);
}

static void wake(nh_part *p, void *state) {
    (void)state;
    double w = nh_speed(p, PIN_SHAFT);
    double k = nh_param(p, PARAM_K) * (1 + nh_param(p, PARAM_SHUT) * nh_stimulus(p, STIM_COVERED));
    nh_torque(p, PIN_SHAFT, nh_stimulus(p, STIM_BLOWN) - nh_stimulus(p, STIM_AIR) * k * w * fabs(w));
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, nh_stimulus(p, STIM_INERTIA));
    grip(p);
    nh_wake_at(p, nh_now(p) + 1);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_JAMMED)
        grip(p);
    if (index == STIM_INERTIA)
        nh_inertia(p, PIN_SHAFT, value);
}

const nh_model fan = {.name = "fan", .state_size = 1, .power = power, .wake = wake, .stimulus = stimulus};
