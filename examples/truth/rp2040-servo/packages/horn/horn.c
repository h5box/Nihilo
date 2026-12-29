#include "nh_model.h"

#define TEN_DEGREES (3.14159265358979323846 / 18)
#define STEP NH_MS

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_tune(p, ELEM_ANGLE_VOLTS, nh_angle(p, PIN_OUT) / TEN_DEGREES);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model horn = {.name = "horn", .state_size = 1, .power = power, .wake = wake};
