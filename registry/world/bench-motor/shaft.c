/* shaft.c - TORQUE has 1 V for each part in `param spring` of 1 Nm that the shaft pushes with, SPEED 1 V for each 1000
 * rpm. */
#include "nh_model.h"

#include <math.h>

#define TURN 6.283185307179586
#define STEP (20 * NH_US)
#define SOFT 0.02 /* rad by which the spring gives way at its full torque */

typedef struct shaft {
    double push;
} shaft;

static void wake(nh_part *p, void *state) {
    shaft *s = state;
    double at = nh_angle(p, PIN_SHAFT), speed = nh_speed(p, PIN_SHAFT), torque = 0;
    double most = 10 / nh_param(p, PARAM_SCALE), stiff = most / SOFT;
    if (nh_stimulus(p, STIM_HOLD) > 0) {
        torque = stiff * (nh_stimulus(p, STIM_ANGLE) / 360 * TURN - at) - stiff * 1e-3 * speed;
        nh_friction(p, PIN_SHAFT, 0, 0);
    } else {
        nh_friction(p, PIN_SHAFT, nh_stimulus(p, STIM_BRAKE), 0);
    }
    nh_torque(p, PIN_SHAFT, torque);
    /* What it takes to hold against the motor, smoothed over a millisecond. */
    s->push += (-torque - s->push) * 0.02;
    nh_tune(p, ELEM_TORQUE_VOLTS, s->push * nh_param(p, PARAM_SCALE));
    nh_tune(p, ELEM_SPEED_VOLTS, speed / TURN * 60 / 1000);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    /* As much as makes the spring swing slower than STEP can follow: 1e-3 s of damping, critical. */
    nh_inertia(p, PIN_SHAFT, 10 / nh_param(p, PARAM_SCALE) / SOFT * 2.5e-7);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model bench_shaft = {.name = "bench_shaft", .state_size = sizeof(shaft), .power = power, .wake = wake};
