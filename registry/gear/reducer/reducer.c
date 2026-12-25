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
    bool started;
    bool broken;
    double zero;
} gear;

static void wake(nh_part *p, void *state) {
    gear *g = state;
    double ratio = nh_param(p, PARAM_RATIO), slack = nh_param(p, PARAM_BACKLASH) / 2;
    double in = nh_speed(p, PIN_IN), out = nh_speed(p, PIN_OUT);
    double diff = nh_angle(p, PIN_IN) / ratio - nh_angle(p, PIN_OUT);
    /* Align the gear's zero twist to the starting pose once both shafts are placed. */
    if (!g->started) {
        g->started = true;
        g->zero = diff;
    }
    double twist = diff - g->zero, rate = in / ratio - out;
    double k = nh_param(p, PARAM_STIFFNESS), c = nh_param(p, PARAM_DAMPING);
    double spring = 0, load = 0;
    /* What touches pushes and never pulls. */
    if (twist > slack) {
        spring = k * (twist - slack);
        load = fmax(spring + c * rate, 0);
    } else if (twist < -slack) {
        spring = k * (twist + slack);
        load = fmin(spring + c * rate, 0);
    }
    double damp = load != 0 ? c : 0;
    /* Each shaft's own viscous term goes into nh_friction() so shaft.c integrates it in closed form;
     * explicit damping in nh_torque() diverges whenever c * STEP / J >= 2. */
    nh_torque(p, PIN_OUT, load != 0 ? spring + damp * (in / ratio) : 0);
    nh_friction(p, PIN_OUT, 0, damp);
    nh_torque(p, PIN_IN, load != 0 ? (-spring + damp * out) / ratio : 0);
    double share = 1 / nh_param(p, PARAM_EFFICIENCY) - 1;
    nh_friction(p, PIN_IN, (fabs(load) * share + nh_param(p, PARAM_FRICTION)) / fabs(ratio), damp / (ratio * ratio));
    if (fabs(load) > nh_param(p, PARAM_MOST) && !g->broken) {
        g->broken = true;
        nh_fault(p, "%.1f Nm at the output, above the %.0f Nm it was tried with", fabs(load), nh_param(p, PARAM_MOST));
    }
    nh_wake_at(p, nh_now(p) + (in == 0 && out == 0 && load == 0 ? REST : STEP));
}

static void power(nh_part *p, void *state, bool on) {
    gear *g = state;
    if (!on)
        return;
    g->started = false;
    nh_inertia(p, PIN_IN, nh_param(p, PARAM_IN_INERTIA));
    nh_inertia(p, PIN_OUT, nh_param(p, PARAM_OUT_INERTIA));
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model reducer = {.name = "reducer", .state_size = sizeof(gear), .power = power, .wake = wake};
