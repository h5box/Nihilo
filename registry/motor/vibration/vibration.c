/* vibration.c - a motor with brushes whose rotor is heavier on one side.
 *
 * The winding is a circuit element, which also turns the shaft. Here are the weight of the rotor and what holds it: at
 * rest the friction that the lowest voltage for a start tells, and while it turns what the swinging weight takes. */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

#define STEP (100003 * NH_NS)
/* s, over which the current is taken for the torque of the start, so that a drive in pulses counts by its mean. */
#define SMOOTH 2e-3
/* rad/s: slower than this it stands. A twentieth of its slowest speed, an estimate. */
#define STANDS 50.0

typedef struct vibration {
    double amps;
    bool turns;
} vibration;

static void hold(nh_part *p, vibration *m) {
    double kt = nh_param(p, PARAM_KT), speed = fabs(nh_speed(p, PIN_SHAFT));
    double starts = kt * nh_param(p, PARAM_STARTS) / nh_param(p, PARAM_OHMS), push = kt * fabs(m->amps);
    if (!m->turns)
        m->turns = push >= starts;
    else if (speed < STANDS && push < starts)
        m->turns = false;
    if (m->turns)
        nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRAG), nh_param(p, PARAM_SWING) * speed);
    else
        nh_friction(p, PIN_SHAFT, starts, 0);
}

static void wake(nh_part *p, void *state) {
    vibration *m = state;
    m->amps += (nh_amps(p, ELEMENT_TURNS) - m->amps) * (1 - nh_exp(-(double)STEP / NH_S / SMOOTH));
    hold(p, m);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    vibration *m = state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_ROTOR));
    hold(p, m);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model vibration_model = {
    .name = "vibration motor", .state_size = sizeof(vibration), .power = power, .wake = wake};
