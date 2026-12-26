/* 0.8 kg x 9.81 m/s2 x 0.3 m = 2.354 Nm where the window lies level, which it does 25 degrees after closed. */
#include "nh_model.h"

#include <math.h>

#define DEGREE 0.017453292519943295

typedef struct {
    bool held;
    double at;
} state;

static void weigh(nh_part *p, state *s) {
    double at = nh_angle(p, PIN_SHAFT), nm = -2.354 * cos(at - 25 * DEGREE);
    bool held = nh_stimulus(p, STIM_HELD) > 0.5;
    if (held && !s->held)
        s->at = at;
    s->held = held;
    if (held) /* two firm hands: 20 N for a millimetre at the front edge */
        nm += 7200 * (s->at - at) - 40 * nh_speed(p, PIN_SHAFT);
    nh_torque(p, PIN_SHAFT, nm);
    nh_wake_at(p, nh_now(p) + (held ? NH_MS / 5 : NH_MS));
}

static void power(nh_part *p, void *st, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, 0.096); /* 0.8 kg x (0.6 m)^2 / 3 */
    nh_stops(p, PIN_SHAFT, 0, 60 * DEGREE);
    weigh(p, st);
}

static void wake(nh_part *p, void *st) {
    weigh(p, st);
}

const nh_model sash = {.name = "sash", .state_size = sizeof(state), .power = power, .wake = wake};
