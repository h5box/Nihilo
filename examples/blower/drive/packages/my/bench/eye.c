/* eye.c - how fast the shaft turns, as a voltage. It weighs nothing and holds nothing back. */
#include "nh_model.h"

#define STEP (500 * NH_US)

typedef struct eye_state {
    double angle;
} eye_state;

static void wake(nh_part *p, void *state) {
    eye_state *e = state;
    double angle = nh_angle(p, PIN_SHAFT), turns = (angle - e->angle) / 6.283185307179586;
    e->angle = angle;
    nh_tune(p, ELEM_SPEED_VOLTS, turns / ((double)STEP / NH_S) * 60 / 1000);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    ((eye_state *)state)->angle = nh_angle(p, PIN_SHAFT);
    nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model eye = {.name = "eye", .state_size = sizeof(eye_state), .power = power, .wake = wake};
