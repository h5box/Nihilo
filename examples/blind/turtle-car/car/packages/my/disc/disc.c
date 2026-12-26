/* Which share of the light of each fork passes the disc: 0 behind a bar, 1 in the middle of a slot. The forks hear it
 * on their shafts as a moment of inertia of 1 + share; those shafts never turn. */
#include <math.h>

#include "nh_model.h"

#define PI 3.14159265358979323846
#define SLOTS 20
/* The light is some 0.5 mm wide, and a slot and a bar together are 3.4 mm where it passes. */
#define EDGE 0.16

typedef struct {
    double told[2], angle, own; /* rad of the shaft and of the disc on it */
    int still;
} disc;

static void look(nh_part *p, disc *d) {
    const double angle = nh_angle(p, PIN_SHAFT), below = nh_param(p, PARAM_BELOW) + nh_stimulus(p, STIM_AXLE);
    /* Below the axle the disc moves to the rear when the car goes forward: a slot passes the front fork first. */
    const double lag = 2 * atan2(nh_param(p, PARAM_REACH), below) / (2 * PI) * SLOTS;
    d->own += (angle - d->angle) * (1 - nh_stimulus(p, STIM_LOOSE));
    const double front = d->own / (2 * PI) * SLOTS + nh_stimulus(p, STIM_START), at[2] = {front, front - lag};
    for (int i = 0; i < 2; i++) {
        double open = nh_stimulus(p, STIM_SLOT) / 2 - fabs(at[i] - floor(at[i]) - 0.5);
        double share = open / EDGE + 0.5;
        share = share < 0 ? 0 : share > 1 ? 1 : share;
        if (fabs(share - d->told[i]) < 0.02 && share != 0 && share != 1)
            continue;
        if (share == d->told[i])
            continue;
        d->told[i] = share;
        nh_inertia(p, i ? PIN_REAR : PIN_FRONT, 1 + share);
    }
    d->still = fabs(angle - d->angle) < 1e-5 ? d->still + 1 : 0;
    d->angle = angle;
    nh_wake_at(p, nh_now(p) + (d->still > 20 ? 4 : 1) * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    disc *d = state;
    if (!on)
        return;
    d->told[0] = d->told[1] = -1;
    nh_inertia(p, PIN_SHAFT, 1e-7);
    nh_friction(p, PIN_FRONT, 1e9, 0);
    nh_friction(p, PIN_REAR, 1e9, 0);
    look(p, d);
}
static void wake(nh_part *p, void *state) {
    look(p, state);
}

const nh_model disc_model = {.name = "disc", .state_size = sizeof(disc), .power = power, .wake = wake};
