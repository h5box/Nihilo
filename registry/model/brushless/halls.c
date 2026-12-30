/* halls.c - the rotor of a motor with permanent magnets, and three sensors that look at it.
 *
 * The windings are the element `pmsm`, which counts the angle from where the magnets lie along U, positive from U over
 * V to W. Each sensor is a switch to ground that lets go while the magnets lie within a quarter of an electrical turn
 * of the angle in `param at-1`, `at-2`, `at-3`.
 *
 * Left out: hysteresis and delay of the sensors, how far they sit from their place, teeth that hold the rotor, iron
 * that saturates, and heat. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define TURN 6.283185307179586
#define SOONEST (2 * NH_US)
#define LATEST (100 * NH_US)

typedef struct rotor {
    int shown; /* one bit for each sensor that lets go, and one that says it was shown at all */
} rotor;

static void wake(nh_part *p, void *state) {
    rotor *r = state;
    static const int PINS[3] = {PIN_H1, PIN_H2, PIN_H3};
    const double at[3] = {nh_param(p, PARAM_AT_1), nh_param(p, PARAM_AT_2), nh_param(p, PARAM_AT_3)};
    double pairs = nh_param(p, PARAM_PAIRS), turns = nh_angle(p, PIN_SHAFT) * pairs / TURN;
    double pace = fabs(nh_speed(p, PIN_SHAFT)) * pairs / TURN;
    bool fed = nh_volts(p, PIN_VHALL) - nh_volts(p, PIN_GND) >= nh_param(p, PARAM_WORKS);
    int now = 8;
    double left = 0.5; /* turns until the next of them changes, whichever way it goes */
    for (int i = 0; i < 3; i++) {
        double away = turns - at[i] / 360;
        away = fabs(away - floor(away + 0.5));
        if (!fed || away < 0.25)
            now |= 1 << i;
        left = fmin(left, fabs(away - 0.25));
    }
    if (now != r->shown) {
        r->shown = now;
        for (int i = 0; i < 3; i++)
            nh_drive(p, PINS[i], now & 1 << i ? NH_Z : NH_LOW);
    }
    /* Half of the way each time, so that it is there within SOONEST of the change even if the motor gets faster. */
    double wait = pace > 0 ? left / pace / 2 * NH_S : LATEST;
    nh_wake_at(p, nh_now(p) + (nh_time)fmin(fmax(wait, SOONEST), LATEST));
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRAG), 0);
    wake(p, state);
}

const nh_model brushless_model = {.name = "brushless", .state_size = sizeof(rotor), .power = power, .wake = wake};
