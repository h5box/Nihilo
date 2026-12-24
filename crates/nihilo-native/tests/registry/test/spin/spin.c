#include "nh_model.h"

#include "nh_math.h"

static void look(nh_part *p) {
#ifdef PIN_B
    nh_note(p, "%.9g %.9g %.9g", nh_angle(p, PIN_SHAFT), nh_speed(p, PIN_SHAFT), nh_amps(p, ELEMENT_M));
    return;
#endif
    nh_note(p, "%.9g %.9g", nh_angle(p, PIN_SHAFT), nh_speed(p, PIN_SHAFT));
}
static void weighs(nh_part *p, bool on) {
    if (on) {
        nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
        nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRY), nh_param(p, PARAM_VISCOUS));
    }
}

#ifdef STIM_VOLTS

#define EVERY (5 * NH_US)
#define TURN 6.283185307179586

/* Voltage across the magnets, and along them what the coils need to keep the current there at 0. */
static void drive(nh_part *p, void *state) {
    (void)state;
    double amps[3] = {nh_amps(p, ELEMENT_U), nh_amps(p, ELEMENT_V), nh_amps(p, ELEMENT_W)};
    double speed = nh_speed(p, PIN_SHAFT), middle = nh_angle(p, PIN_SHAFT) + speed * EVERY / NH_S / 2, q = 0;
    double turns[3];
    for (int i = 0; i < 3; i++) {
        turns[i] = middle * 7 / TURN - i / 3.0;
        turns[i] -= (double)(long)turns[i];
        /* The current of a supply is what flows into its plus. */
        q += 2.0 / 3 * amps[i] * nh_sin_turns(turns[i]);
    }
    double across = nh_stimulus(p, STIM_VOLTS), along = -speed * 7 * 50e-6 * q;
    int params[3] = {ELEM_U_VOLTS, ELEM_V_VOLTS, ELEM_W_VOLTS};
    for (int i = 0; i < 3; i++) {
        nh_tune(p, params[i], along * nh_sin_turns(turns[i] + 0.25) - across * nh_sin_turns(turns[i]));
    }
    nh_wake_at(p, nh_now(p) + EVERY);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    weighs(p, on);
    nh_wake_at(p, nh_now(p));
}
static void turned(nh_part *p, void *state, int which, double value) {
    (void)state;
    if (which == STIM_LOAD) {
        nh_torque(p, PIN_SHAFT, value);
    } else if (which == STIM_LOOK) {
        look(p);
    }
}
const nh_model phased = {.name = "phased", .power = power, .wake = drive, .stimulus = turned};

#else

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    weighs(p, on);
}
static void turned(nh_part *p, void *state, int which, double value) {
    (void)state;
    if (which == STIM_LOAD) {
        nh_torque(p, PIN_SHAFT, value);
    } else if (which == STIM_LOOK) {
        look(p);
    }
}
#ifdef PIN_B
const nh_model brushed = {.name = "brushed", .power = power, .stimulus = turned};
#else
const nh_model switched = {.name = "switched", .power = power, .stimulus = turned};
#endif
#endif
