/* What gives way between the rotor and the window: the last wheels, 30 mm of an 8 mm shaft (80 GPa x 402 mm4 /
 * 30 mm = 1070 Nm/rad) and the window's own rail. All of it together, 700 Nm/rad, is an estimate.
 *
 * With play the teeth touch on one side or on the other. A window in the air hangs on the side that holds it up; one
 * that is shut was pressed on its frame, so the rotor has all of the play before it when it opens. */
#include "nh_model.h"

#include <math.h>

#define NM_PER_RAD 700.0
#define NMS_PER_RAD 3.0 /* a sixth of the critical damping of the window on this spring */
#define DEGREE 0.017453292519943295

typedef struct {
    double offset, said;
    bool begun;
} state;

static void turn(nh_part *p, state *s) {
    double twist = nh_angle(p, PIN_ROTOR) + s->offset - nh_angle(p, PIN_HINGE);
    double play = nh_stimulus(p, STIM_PLAY) * DEGREE, wound = twist > 0 ? twist : twist < -play ? twist + play : 0;
    double nm = NM_PER_RAD * wound + NMS_PER_RAD * (nh_speed(p, PIN_ROTOR) - nh_speed(p, PIN_HINGE));
    /* Teeth push and do not pull. */
    if (play > 0 && nm * wound <= 0)
        nm = 0;
    /* Only what has changed is said again: each word costs the simulator a new beginning. */
    if (fabs(nm - s->said) > 0.03) {
        s->said = nm;
        nh_torque(p, PIN_ROTOR, -nm);
        nh_torque(p, PIN_HINGE, nm);
    }
    nh_wake_at(p, nh_now(p) + 2 * NH_MS);
}

static void power(nh_part *p, void *st, bool on) {
    state *s = st;
    if (!on)
        return;
    nh_inertia(p, PIN_ROTOR, 0.01);
    nh_inertia(p, PIN_HINGE, 0.01);
    s->offset = nh_angle(p, PIN_HINGE) - nh_angle(p, PIN_ROTOR);
    turn(p, s);
}

static void wake(nh_part *p, void *st) {
    state *s = st;
    if (!s->begun && nh_angle(p, PIN_HINGE) < 0.1 * DEGREE)
        s->offset -= nh_stimulus(p, STIM_PLAY) * DEGREE;
    s->begun = true;
    turn(p, s);
}

const nh_model gear = {.name = "gear", .state_size = sizeof(state), .power = power, .wake = wake};
