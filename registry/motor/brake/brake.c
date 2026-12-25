/* A spring holds the shaft, a coil draws it off. Left out: the heat of a shaft that is braked while it turns, wear, and
 * the iron, which makes the coil slower at first. */
#include "nh_model.h"
#include <math.h>

#define RATED 24.0
#define STEP (100 * NH_US)

typedef struct brake {
    nh_time since; /* it has been pulled, or let go, against what it does */
    bool open, told;
} brake;

static void wake(nh_part *p, void *state) {
    brake *b = state;
    nh_time now = nh_now(p);
    double share = fabs(nh_amps(p, ELEMENT_COIL)) / (RATED / nh_param(p, PARAM_OHMS));
    bool changes = b->open ? share < nh_param(p, PARAM_DROPS) : share > nh_param(p, PARAM_PULLS);
    if (!changes)
        b->since = now;
    double wait = nh_param(p, b->open ? PARAM_CLOSES : PARAM_OPENS);
    if ((double)(now - b->since) >= wait * NH_S) {
        b->open = !b->open;
        b->since = now;
        nh_friction(p, PIN_SHAFT, b->open ? 0 : nh_param(p, PARAM_HOLDS), 0);
    }
    double speed = fabs(nh_speed(p, PIN_SHAFT));
    if (speed > nh_param(p, PARAM_FASTEST) && !b->told) {
        b->told = true;
        nh_fault(p, "its shaft turns %.0f times a minute, %.0f are the most", speed * 9.549297,
                 nh_param(p, PARAM_FASTEST) * 9.549297);
    }
    nh_wake_at(p, now + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_ROTOR));
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_HOLDS), 0);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model brake_model = {.name = "brake", .state_size = sizeof(brake), .power = power, .wake = wake};
