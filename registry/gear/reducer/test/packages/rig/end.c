/* end.c - a heavy machine on one end of a gear. */
#include "nh_model.h"
#include <math.h>

#define STEP (10 * NH_US)
#define INERTIA 0.01
#define SPRING 100000.0 /* Nm/rad of the holder */

typedef struct end {
    double felt;
} end;

static void wake(nh_part *p, void *state) {
    end *e = state;
    double at = nh_angle(p, PIN_SHAFT), speed = nh_speed(p, PIN_SHAFT), torque = nh_stimulus(p, STIM_PUSH);
    bool by_itself = false;
    if (nh_stimulus(p, STIM_HOLD) > 0)
        torque = SPRING * (nh_stimulus(p, STIM_ANGLE) - at) - 40 * speed;
    else if (nh_stimulus(p, STIM_TURN) > 0)
        torque = 50 * (nh_stimulus(p, STIM_SPEED) - speed);
    else
        by_itself = true;
    nh_torque(p, PIN_SHAFT, torque);
    nh_friction(p, PIN_SHAFT, nh_stimulus(p, STIM_RUBS), 0);
    e->felt += ((by_itself ? 0 : -torque) - e->felt) * 0.01;
    nh_tune(p, ELEM_TORQUE_VOLTS, e->felt);
    nh_tune(p, ELEM_ANGLE_VOLTS, at * 10);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, INERTIA);
    double start = nh_stimulus(p, STIM_START);
    if (start != 0) {
        nh_stops(p, PIN_SHAFT, start, start);
        nh_stops(p, PIN_SHAFT, -INFINITY, INFINITY);
    }
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model end_model = {.name = "end", .state_size = sizeof(end), .power = power, .wake = wake};
