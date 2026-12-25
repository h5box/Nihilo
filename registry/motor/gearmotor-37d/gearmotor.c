/* A motor with brushes and its gear as one: what the gear takes away grows with what it passes on. */
#include "nh_model.h"

#include <math.h>

#define KT 1.126           /* Nm/A at the output, as in the element */
#define IDLE_NM 0.062      /* 0.055 A turn it without a load */
#define PASSES 0.67        /* 0.754 Nm/A of the graph over KT */
#define INERTIA 5e-3       /* kg m2: an estimate, see package.nhl */
#define STEP (100 * NH_US) /* the current changes over 5 mH / 7.71 ohm = 0.65 ms */

typedef struct gearmotor_state {
    char nothing;
} gearmotor_state;

static void wake(nh_part *p, void *state) {
    (void)state;
    double push = fabs(nh_amps(p, ELEMENT_TURNS)) * KT - IDLE_NM;
    double lost = push > 0 ? push * (1 - PASSES) : 0;
    nh_friction(p, PIN_SHAFT, IDLE_NM + lost + nh_stimulus(p, STIM_LOAD), 0);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, INERTIA);
    wake(p, state);
}

const nh_model gearmotor = {.name = "gearmotor", .state_size = sizeof(gearmotor_state), .power = power, .wake = wake};
