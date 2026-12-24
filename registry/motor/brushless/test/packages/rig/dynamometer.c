/* dynamometer.c - 1 V is 0.1 Nm that the shaft pushes with, and 10 turns in a second. */
#include "nh_model.h"

#define TURN 6.283185307179586
#define STEP (10 * NH_US)
#define INERTIA 1e-4
#define SPRING 100.0

typedef struct bench {
    double push;
} bench;

static void wake(nh_part *p, void *state) {
    bench *b = state;
    double at = nh_angle(p, PIN_SHAFT), speed = nh_speed(p, PIN_SHAFT), torque = 0;
    if (nh_stimulus(p, STIM_HOLD) > 0)
        torque = SPRING * (nh_stimulus(p, STIM_ANGLE) / 360 * TURN - at) - 0.2 * speed;
    else if (nh_stimulus(p, STIM_TURN) > 0)
        torque = 0.5 * (nh_stimulus(p, STIM_HERTZ) * TURN - speed);
    nh_torque(p, PIN_SHAFT, torque);
    /* What it takes to hold against the motor, smoothed over a millisecond. */
    b->push += (-torque - b->push) * 0.01;
    nh_tune(p, ELEM_TORQUE_VOLTS, b->push * 10);
    nh_tune(p, ELEM_SPEED_VOLTS, speed / TURN / 10);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, INERTIA);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model dynamometer = {.name = "dynamometer", .state_size = sizeof(bench), .power = power, .wake = wake};
