/* What a gear motor adds to its winding: weight that turns, and friction of the gear.
 *
 * Fitted to the published numbers at the slow shaft: with a constant part of 9.5 mN m and 70 % of the torque of the
 * winding lost in the gear, it takes 153 mA without load (published: 150 to 160) and holds 83 mN m at 6 V and 1.5 A
 * (published: 78). The inertia is that of a rotor of 5.6e-8 kg m2 behind 1:48, an estimate. */
#include <math.h>

#include "nh_model.h"

/* It looks every 2 ms while a current flows and every 5 ms while none does. */
typedef struct {
    double lost;
    bool swapped;
} gear;

static void drag(nh_part *p, gear *g) {
    const double amps = fabs(nh_amps(p, ELEMENT_M));
    /* A gear that stands holds harder; it lets go at once when it is overcome, and that is seen at the next look. */
    const double holds = fabs(nh_speed(p, PIN_SHAFT)) < 0.05 ? nh_stimulus(p, STIM_STICKS) : 1;
    const double lost = 0.0095 * nh_stimulus(p, STIM_DRAG) * holds + 0.70 * nh_stimulus(p, STIM_CONSTANT) * amps;
    const bool swapped = nh_stimulus(p, STIM_SWAPPED) >= 0.5;
    if (swapped != g->swapped) {
        g->swapped = swapped;
        nh_tune(p, ELEM_M_KT, (swapped ? -1 : 1) * nh_stimulus(p, STIM_CONSTANT));
    }
    if (fabs(lost - g->lost) > 0.01 * g->lost) {
        g->lost = lost;
        nh_friction(p, PIN_SHAFT, lost, 1e-4);
    }
    nh_wake_at(p, nh_now(p) + (amps > 1e-3 ? 2 : 5) * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, 1.3e-4);
    drag(p, state);
}

static void wake(nh_part *p, void *state) {
    drag(p, state);
}

const nh_model tt_motor_model = {.name = "tt_motor", .state_size = sizeof(gear), .power = power, .wake = wake};
