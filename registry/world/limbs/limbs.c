/* limbs.c - shafts whose bodies somebody outside moves; package.nhl has the protocol.
 *
 * A shaft gets an inertia and a torque for a millisecond. What it did with them says what the servo
 * gave: only that goes out, so a motor without a load outside just turns. */
#include "nh_model.h"

#include <string.h>

enum { SHAFTS = 14, FROM_HOST = 2 * sizeof(double) };

#define RADIANS (3.14159265358979323846 / 180)
/* Servos look at their shafts on every full millisecond. */
#define EARLY (10 * NH_US)

typedef struct shaft {
    double from;    /* rad: there the shaft counts from 0 */
    double inertia; /* of all on the shaft while the torque below holds, kg m2 */
    double torque;  /* that of the bodies, N m */
    double speed;   /* when both were told */
} shaft;

typedef struct limbs {
    nh_time told;
    size_t got;
    uint8_t in[SHAFTS * FROM_HOST];
    shaft shaft[SHAFTS];
} limbs;

static const int PIN[SHAFTS] = {PIN_S1, PIN_S2, PIN_S3,  PIN_S4,  PIN_S5,  PIN_S6,  PIN_S7,
                                PIN_S8, PIN_S9, PIN_S10, PIN_S11, PIN_S12, PIN_S13, PIN_S14};
static const int START[SHAFTS] = {PARAM_A1, PARAM_A2, PARAM_A3,  PARAM_A4,  PARAM_A5,  PARAM_A6,  PARAM_A7,
                                  PARAM_A8, PARAM_A9, PARAM_A10, PARAM_A11, PARAM_A12, PARAM_A13, PARAM_A14};

static size_t joints(nh_part *p) {
    double n = nh_param(p, PARAM_JOINTS);
    return n < 1 ? 1 : n > SHAFTS ? SHAFTS : (size_t)n;
}

static void put(nh_part *p, double x) {
    uint64_t bits;
    memcpy(&bits, &x, sizeof bits);
    for (int i = 0; i < 8; i++)
        nh_console(p, (uint8_t)(bits >> 8 * i));
}

static double get(const uint8_t *at) {
    uint64_t bits = 0;
    double x;
    for (int i = 0; i < 8; i++)
        bits |= (uint64_t)at[i] << 8 * i;
    memcpy(&x, &bits, sizeof x);
    return x;
}

static void limbs_wake(nh_part *p, void *state) {
    limbs *l = state;
    double since = (double)(nh_now(p) - l->told) * 1e-12;
    for (size_t i = 0; i < joints(p); i++) {
        shaft *s = &l->shaft[i];
        double speed = nh_speed(p, PIN[i]);
        put(p, s->from + nh_angle(p, PIN[i]));
        put(p, speed);
        put(p, since > 0 ? s->inertia * (speed - s->speed) / since - s->torque : 0);
    }
    nh_wake_at(p, nh_now(p) + NH_MS);
}

static void limbs_told(nh_part *p, void *state, uint8_t byte) {
    limbs *l = state;
    l->in[l->got++] = byte;
    if (l->got < joints(p) * FROM_HOST)
        return;
    l->got = 0;
    l->told = nh_now(p);
    for (size_t i = 0; i < joints(p); i++) {
        shaft *s = &l->shaft[i];
        double inertia = get(l->in + i * FROM_HOST), torque = get(l->in + i * FROM_HOST + 8);
        if (!(inertia >= 0 && inertia < 1e6 && torque > -1e6 && torque < 1e6)) {
            nh_fault(p, "shaft %zu is told an inertia of %g kg m2 and a torque of %g Nm", i + 1, inertia, torque);
            continue;
        }
        nh_inertia(p, PIN[i], inertia);
        nh_torque(p, PIN[i], torque);
        s->inertia = inertia + nh_on_shaft(p, PIN[i]).inertia;
        s->torque = torque;
        s->speed = nh_speed(p, PIN[i]);
    }
}

static void limbs_power(nh_part *p, void *state, bool on) {
    limbs *l = state;
    if (!on)
        return;
    for (size_t i = 0; i < SHAFTS; i++)
        l->shaft[i].from = nh_param(p, START[i]) * RADIANS;
    nh_wake_at(p, nh_now(p) + NH_MS - EARLY);
}

const nh_model limbs_model = {
    .state_size = sizeof(limbs),
    .power = limbs_power,
    .wake = limbs_wake,
    .console = limbs_told,
};
