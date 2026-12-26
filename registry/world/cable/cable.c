/* A cable is as long and as thick as somebody says. */
#include "nh_math.h"
#include "nh_model.h"

#define HENRIES_PER_METRE 1e-6
#define OHM_METRES 17.2e-9 /* copper at 20 C */
#define LEAST_METRES 0.01  /* the plug alone */

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    double metres = nh_param(p, PARAM_METRES);
    metres = metres > LEAST_METRES ? metres : LEAST_METRES;
    double radius = 0.127e-3 / 2 * nh_pow(92, (36 - nh_param(p, PARAM_GAUGE)) / 39);
    nh_tune(p, ELEM_WIRE_HENRIES, metres * HENRIES_PER_METRE);
    nh_tune(p, ELEM_WIRE_DCR, 2 * metres * OHM_METRES / (3.14159265358979 * radius * radius));
}

const nh_model cable = {.name = "cable", .state_size = 1, .power = power};
