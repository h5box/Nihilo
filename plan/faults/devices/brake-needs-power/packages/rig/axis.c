/* A weight that sinks when nobody holds it. Down below it stays. */
#include "nh_model.h"

#define STEP NH_MS

typedef struct axis {
    double metres, speed; /* downwards */
} axis;

static void on_power(nh_part *p, void *state, bool on) {
    axis *a = state;
    if (on) {
        a->metres = 0.5;
        nh_wake_at(p, nh_now(p) + 200 * NH_MS); /* somebody holds it until the device is awake */
    }
}

static void on_wake(nh_part *p, void *state) {
    axis *a = state;
    double seconds = (double)STEP / (double)NH_S, amps = nh_amps(p, ELEMENT_MAGNET);
    bool held = amps > nh_param(p, PARAM_GRIPS) || amps < -nh_param(p, PARAM_GRIPS);
    a->speed = held ? 0 : a->speed + nh_param(p, PARAM_FALLS) * seconds;
    a->metres -= a->speed * seconds;
    if (a->metres < 0) {
        a->metres = 0;
    }
    nh_tune(p, ELEM_SAYS_VOLTS, a->metres * 10);
    nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model axis_model = {.name = "axis", .state_size = sizeof(axis), .power = on_power, .wake = on_wake};
