#include "nh_model.h"

#define DEGREES (180 / 3.14159265358979323846)
#define STEP (500 * NH_US)

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_tune(p, ELEM_ANGLE_VOLTS, nh_angle(p, PIN_OUT) * DEGREES / 10);
    nh_tune(p, ELEM_SPEED_VOLTS, nh_speed(p, PIN_OUT) * DEGREES / 100);
    nh_torque(p, PIN_OUT, nh_stimulus(p, STIM_TORQUE));
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model arm = {.name = "arm", .state_size = 1, .power = power, .wake = wake};
