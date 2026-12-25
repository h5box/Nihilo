/* reducer.c - a gear between two shafts: a spring with a dead zone, and friction that follows the load.
 *
 * The twist is counted at the output: how far the input is ahead of it. Within the backlash
 * nothing is passed on; beyond, stiffness and damping are.
 *
 * With an efficiency e, friction at the input is what the load needs there times 1 / e - 1. The input
 * then has to push with load / (ratio e) to turn the output, and a load that turns the input comes through
 * with 2 - 1 / e: below one half the gear holds by itself. To that comes friction that is there without a load.
 *
 * Left out: heat, wear, stiffness that grows with the load, the ripple of the discs. */
#include "nh_model.h"
#include <math.h>

#define STEP (10 * NH_US)
#define REST (100 * NH_US)

typedef struct gear {
    bool broken;
} gear;

static void wake(nh_part *p, void *state) {
    gear *g = state;
    double ratio = nh_param(p, PARAM_RATIO), slack = nh_param(p, PARAM_BACKLASH) / 2;
    double in = nh_speed(p, PIN_IN), out = nh_speed(p, PIN_OUT);
    double twist = nh_angle(p, PIN_IN) / ratio - nh_angle(p, PIN_OUT), rate = in / ratio - out;
    double load = 0;
    /* What touches pushes and never pulls. */
    if (twist > slack)
        load = fmax(nh_param(p, PARAM_STIFFNESS) * (twist - slack) + nh_param(p, PARAM_DAMPING) * rate, 0);
    else if (twist < -slack)
        load = fmin(nh_param(p, PARAM_STIFFNESS) * (twist + slack) + nh_param(p, PARAM_DAMPING) * rate, 0);
    nh_torque(p, PIN_OUT, load);
    nh_torque(p, PIN_IN, -load / ratio);
    double share = 1 / nh_param(p, PARAM_EFFICIENCY) - 1;
    nh_friction(p, PIN_IN, (fabs(load) * share + nh_param(p, PARAM_FRICTION)) / fabs(ratio), 0);
    if (fabs(load) > nh_param(p, PARAM_MOST) && !g->broken) {
        g->broken = true;
        nh_fault(p, "%.1f Nm at the output, above the %.0f Nm it was tried with", fabs(load), nh_param(p, PARAM_MOST));
    }
    nh_wake_at(p, nh_now(p) + (in == 0 && out == 0 ? REST : STEP));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_IN, nh_param(p, PARAM_IN_INERTIA));
    nh_inertia(p, PIN_OUT, nh_param(p, PARAM_OUT_INERTIA));
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model reducer = {.name = "reducer", .state_size = sizeof(gear), .power = power, .wake = wake};
