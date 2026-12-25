#include "nh_model.h"

#include <math.h>

#define RPM (60 / 6.283185307179586) /* of a rad/s */
#define STEP (100 * NH_US)
#define STANDS 1e-6 /* rad/s: nothing that anybody reads, and an end to the approach */
#define SMOOTH 0.1  /* STEP over a millisecond */

typedef struct tacho {
    double speed;
} tacho;

static void wake(nh_part *p, void *state) {
    tacho *t = state;
    double speed = nh_speed(p, PIN_SHAFT), before = t->speed;
    t->speed = fabs(speed - before) < STANDS ? speed : before + (speed - before) * SMOOTH;
    if (t->speed != before)
        nh_tune(p, ELEM_SPEED_VOLTS, t->speed * RPM / 100);
    nh_friction(p, PIN_SHAFT, nh_stimulus(p, STIM_LOAD), 0);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model tachometer = {.name = "tachometer", .state_size = sizeof(tacho), .power = power, .wake = wake};
