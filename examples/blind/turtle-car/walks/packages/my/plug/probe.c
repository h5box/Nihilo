/* A probe tells the volts at its tip on a shaft that never turns, as a moment of inertia of 1 + volts. */
#include <math.h>

#include "nh_model.h"

typedef struct {
    double told;
} told;

static void probe(nh_part *p, told *t) {
    const double volts = fmax(0, nh_volts(p, PIN_TIP));
    if (fabs(volts - t->told) > 0.01) {
        t->told = volts;
        nh_inertia(p, PIN_TELLS, 1 + volts);
    }
    nh_wake_at(p, nh_now(p) + 2 * NH_MS);
}

static void probe_power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_TELLS, 1);
    nh_friction(p, PIN_TELLS, 1e9, 0);
    probe(p, state);
}
static void probe_wake(nh_part *p, void *state) {
    probe(p, state);
}

const nh_model probe_model = {.name = "probe", .state_size = sizeof(told), .power = probe_power, .wake = probe_wake};
