/* Lets the shaft turn freely, or holds it with a large machine: 0.01 kg m2, and a controller of its speed. */
#include "nh_model.h"

#define STEP (10 * NH_US)

typedef struct brake {
    double push;
} brake;

static void wake(nh_part *p, void *state) {
    brake *b = state;
    double torque = 0;
    bool stops = nh_stimulus(p, STIM_STOPS) > 0;
    bool drives = stops || nh_stimulus(p, STIM_DRIVES) > 0;
    double hertz = stops ? 5.25 : nh_stimulus(p, STIM_HERTZ);
    nh_tune(p, ELEM_STOP_CLOSED, stops ? 0 : 1);
    nh_inertia(p, PIN_SHAFT, drives ? 0.01 : 1e-4);
    if (drives)
        torque = 50 * (hertz * 6.283185307179586 - nh_speed(p, PIN_SHAFT));
    nh_torque(p, PIN_SHAFT, torque);
    b->push += (-torque - b->push) * 0.01;
    nh_tune(p, ELEM_TORQUE_VOLTS, b->push * 10);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, 1e-4);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model brake_model = {.name = "brake", .state_size = sizeof(brake), .power = power, .wake = wake};
