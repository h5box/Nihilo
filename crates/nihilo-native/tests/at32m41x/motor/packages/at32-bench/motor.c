#include "nh_model.h"

static void power(nh_part *p, void *state, bool on) {
    (void)state, (void)on;
    nh_inertia(p, PIN_SHAFT, 2.4e-6); /* kg m2 */
    nh_friction(p, PIN_SHAFT, 0.002, 1e-6);
}
const nh_model motor = {.name = "motor", .power = power};
