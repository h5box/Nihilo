/* A gear motor from the four numbers on its label. What the label does not say is an estimate:
 * winding 20 mH, rotor 1e-6 kg m2 behind a gear of 1:2750, winding 10 K warmer than the air, and how the
 * losses of the gear divide into what it always takes and what grows with the load. */
#include "nh_model.h"

#include <math.h>

#define KT 95.5      /* Nm/A at the slow shaft */
#define FREE_NM 14.3 /* 0.15 A x KT */
#define INERTIA 7.6  /* kg m2: 1e-6 x 2750^2 */

typedef struct {
    double load, friction, ohms, kt;
} state;

static void settle(nh_part *p, state *s) {
    /* 0.75 A above the free current give strength x 2.94 Nm: so many Nm of the motor are needed for one of load. */
    double strength = nh_stimulus(p, STIM_WEAK) > 0.5 ? 1 : nh_stimulus(p, STIM_STRENGTH);
    double each = KT * 0.75 / (2.94 * strength);
    s->load += 0.3 * (nh_on_shaft(p, PIN_SHAFT).torque - s->load);
    double kt = nh_stimulus(p, STIM_CROSSED) > 0.5 ? -KT : KT;
    if (kt != s->kt) {
        s->kt = kt;
        nh_tune(p, ELEM_M_KT, kt);
    }
    double pull = nh_amps(p, ELEMENT_M) * kt / KT;
    double load = fabs(s->load);
    /* Against the load the gear loses all of it, with the load a worm still brakes, but less. */
    double lost = pull * s->load > 0 ? fmin(each - 2, 3) : each - 1;
    /* Only what has changed is said again: each word costs the simulator a new beginning. */
    double friction = FREE_NM + lost * load;
    if (fabs(friction - s->friction) > 1) {
        s->friction = friction;
        nh_friction(p, PIN_SHAFT, friction, 0);
    }
    double ohms = 26.7 * nh_stimulus(p, STIM_WINDING) * (1 + 0.0039 * (nh_ambient(p) + 10 - 20));
    if (fabs(ohms - s->ohms) > 0.1) {
        s->ohms = ohms;
        nh_tune(p, ELEM_M_OHMS, ohms);
    }
}

static void power(nh_part *p, void *st, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, INERTIA);
    settle(p, st);
    nh_wake_at(p, nh_now(p) + 2 * NH_MS);
}

static void wake(nh_part *p, void *st) {
    settle(p, st);
    nh_wake_at(p, nh_now(p) + 2 * NH_MS);
}

const nh_model gearmotor = {.name = "gearmotor", .state_size = sizeof(state), .power = power, .wake = wake};
