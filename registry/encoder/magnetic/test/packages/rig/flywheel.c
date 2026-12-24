/* flywheel.c - what a motor would be: torque, inertia, no friction. */
#include "nh_model.h"

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
        nh_torque(p, PIN_SHAFT, nh_stimulus(p, STIM_TORQUE));
    }
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    nh_torque(p, PIN_SHAFT, value);
}

const nh_model flywheel = {.name = "flywheel", .power = power, .stimulus = stimulus};
