/* A rotor with fifty teeth between two windings, and a carriage on its belt. */
#include "nh_math.h"
#include "nh_model.h"

#define TAU 6.283185307179586
#define TEETH 50.0
#define TORQUE 0.209 /* Nm for an ampere in one winding, and volts for a radian in a second */
#define ROTOR 82e-7  /* kg m2 */
/* The rotor swings in its step at some 100 Hz: a fortieth of that. */
#define LOOK (200 * NH_US)
#define STEP 50e-6
/* Of the torque at which a swing dies away within some ten milliseconds: an estimate. */
#define DAMPING 1e-3
#define VOLTS_PER_MM 0.01
#define ZERO_VOLTS 1.5

typedef struct motor {
    double angle, speed; /* radians */
    nh_time since;
} motor;

static double sine(double x) {
    double turns = x / TAU;
    return nh_sin(x - TAU * (double)(int64_t)turns);
}

static void move(nh_part *p, motor *m) {
    nh_time now = nh_now(p);
    double left = (double)(now - m->since) / (double)NH_S;
    double metres = nh_param(p, PARAM_MM_PER_TURN) / 1000 / TAU; /* for a radian */
    double inertia = ROTOR + nh_param(p, PARAM_KILOS) * metres * metres;
    double friction = nh_param(p, PARAM_NEWTONS) * metres, push = nh_stimulus(p, STIM_PUSH) * metres;
    double a = nh_amps(p, ELEMENT_RA), b = nh_amps(p, ELEMENT_RB);
    m->since = now;
    if (nh_stimulus(p, STIM_JAMMED) > 0.5) {
        m->speed = 0;
        return;
    }
    while (left > 0) {
        double dt = left < STEP ? left : STEP;
        double torque = TORQUE * (b * sine(TEETH * m->angle + TAU / 4) - a * sine(TEETH * m->angle)) + push;
        torque -= DAMPING * m->speed;
        double speed = m->speed + torque / inertia * dt, brake = friction / inertia * dt;
        /* Friction stops it, and does not turn it. */
        speed = speed > brake ? speed - brake : speed < -brake ? speed + brake : 0;
        m->angle += (m->speed + speed) / 2 * dt;
        m->speed = speed;
        left -= dt;
    }
}

static void show(nh_part *p, const motor *m) {
    nh_tune(p, ELEM_EA_VOLTS, -TORQUE * m->speed * sine(TEETH * m->angle));
    nh_tune(p, ELEM_EB_VOLTS, TORQUE * m->speed * sine(TEETH * m->angle + TAU / 4));
    nh_tune(p, ELEM_PLACE_VOLTS, ZERO_VOLTS + VOLTS_PER_MM * m->angle / TAU * nh_param(p, PARAM_MM_PER_TURN));
}

static void wake(nh_part *p, void *state) {
    motor *m = state;
    move(p, m);
    show(p, m);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    motor *m = state;
    if (!on)
        return;
    m->angle = m->speed = 0;
    m->since = nh_now(p);
    wake(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    wake(p, state);
    if (index == STIM_UNPLUGGED) {
        nh_tune(p, ELEM_PA_CLOSED, value <= 0.5);
        nh_tune(p, ELEM_PB_CLOSED, value <= 0.5);
    }
}

const nh_model nema17 = {
    .name = "nema17",
    .state_size = sizeof(motor),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
