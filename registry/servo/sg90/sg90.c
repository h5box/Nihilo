/* A servo that a pulse tells where to stand: a motor, its gears, a potentiometer on the shaft and an amplifier for the
 * difference.
 *
 * With the end of each pulse the electronics compare it with one of their own, as long as the potentiometer says, and
 * drive the motor for a time that grows with the difference, until the next pulse at the latest. So it turns with less
 * torque near its goal, hangs back under a load, and lets go when no pulse comes. No maker publishes his electronics;
 * that they do it like this is how such servos are described everywhere, and the numbers of it are estimates, marked
 * below.
 *
 * Not in here: the play of the gears, the heat of the winding, which destroys a real one that is blocked for long, and
 * the limit of the plastic. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define DEGREE (3.14159265358979323846 / 180)
#define TICK (500 * NH_US)

/* Estimates, all of them. */
#define ON_VOLTS 3.0
#define OFF_VOLTS 2.7
#define STRETCH 150.0                /* the motor is driven so many times as long as the pulse is wrong */
#define SHORTEST_PULSE (200 * NH_US) /* below and above it hears no pulse */
#define LONGEST_PULSE (3 * NH_MS)
#define LETS_GO (100 * NH_MS) /* after the last pulse */
#define CRAWLS 0.05           /* rad/s: below, more friction */
#define BLOCKED (500 * NH_MS) /* until somebody is told */

typedef struct servo {
    nh_time tick;
    nh_time rose, heard; /* the last pulse */
    nh_time until;       /* the motor is driven */
    nh_time blocked;     /* driven time without a turn */
    int way;             /* 1: to longer pulses */
    bool alive, pulsed, told;
} servo;

static double pulse_per_radian(nh_part *p) {
    return (nh_param(p, PARAM_HIGH) - nh_param(p, PARAM_LOW)) / (nh_param(p, PARAM_TRAVEL) * DEGREE);
}

static double shaft(nh_part *p) {
    return nh_param(p, PARAM_ANGLE) * DEGREE + nh_angle(p, PIN_OUT);
}

static bool holds(nh_part *p, const servo *v) {
    return v->alive && v->pulsed && nh_now(p) - v->heard < LETS_GO;
}

/* What the shaft feels and the supply gives from now on. */
static void act(nh_part *p, servo *v) {
    double volts = nh_volts(p, PIN_VCC), speed = nh_speed(p, PIN_OUT);
    double ohms = nh_param(p, PARAM_OHMS), kt = nh_param(p, PARAM_KT), passes = nh_param(p, PARAM_PASSES);
    bool driven = v->alive && nh_now(p) < v->until;
    /* Between two drives the bridge shorts the motor, which brakes. */
    bool closed = driven || holds(p, v);
    double at_winding = driven ? v->way * volts : 0;
    double dry = nh_param(p, PARAM_FRICTION) + (fabs(speed) < CRAWLS ? nh_param(p, PARAM_STILL) : 0);
    nh_friction(p, PIN_OUT, dry, closed ? passes * kt * kt / ohms : 0);
    nh_torque(p, PIN_OUT, passes * kt * at_winding / ohms + nh_stimulus(p, STIM_TORQUE));
    double amps = driven ? (volts - v->way * kt * speed) / ohms : 0;
    nh_load(p, PIN_VCC, (v->alive ? nh_param(p, PARAM_IDLE) : 0) + (amps > 0 ? amps : 0));
}

static void look_at_supply(nh_part *p, servo *v) {
    double volts = nh_volts(p, PIN_VCC);
    if (v->alive ? volts >= OFF_VOLTS : volts < ON_VOLTS)
        return;
    v->alive = !v->alive;
    v->pulsed = false;
    v->rose = v->until = 0;
}

static void look_for_blockage(nh_part *p, servo *v) {
    if (!v->alive || fabs(nh_speed(p, PIN_OUT)) >= CRAWLS || nh_now(p) - v->heard > LETS_GO)
        v->blocked = 0;
    else if (nh_now(p) < v->until)
        v->blocked += TICK;
    if (v->blocked < BLOCKED || v->told)
        return;
    v->told = true;
    double end = nh_param(p, PARAM_STOPS) / 2, at = shaft(p) / DEGREE;
    nh_note(p, "it pushes and does not turn, at %.0f degrees%s: a real one gets hot and burns, which is not simulated",
            at, fabs(at) > end - 0.1 ? ", against the stop inside" : "");
}

static void plan(nh_part *p, const servo *v) {
    nh_wake_at(p, v->until > nh_now(p) && v->until < v->tick ? v->until : v->tick);
}

static void pulse_ends(nh_part *p, servo *v) {
    nh_time now = nh_now(p), lasted = now - v->rose;
    if (!v->rose || lasted < SHORTEST_PULSE || lasted > LONGEST_PULSE)
        return;
    double own = nh_param(p, PARAM_MIDDLE) + shaft(p) * pulse_per_radian(p);
    double wrong = (double)lasted / NH_S - own;
    v->heard = now;
    v->pulsed = true;
    v->way = wrong > 0 ? 1 : -1;
    /* The dead band is what may change without an answer, half of it on either side. */
    v->until = fabs(wrong) > nh_param(p, PARAM_DEAD) / 2 ? now + (nh_time)(STRETCH * fabs(wrong) * NH_S) : now;
    /* Without a further pulse the drive ends as well: with one, that one decides. */
    if (v->until > now + LETS_GO)
        v->until = now + LETS_GO;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    servo *v = state;
    if (pin != PIN_SIG || !v->alive)
        return;
    if (high) {
        v->rose = nh_now(p);
        return;
    }
    pulse_ends(p, v);
    v->rose = 0;
    act(p, v);
    plan(p, v);
}

static void wake(nh_part *p, void *state) {
    servo *v = state;
    if (v->tick <= nh_now(p)) {
        look_at_supply(p, v);
        look_for_blockage(p, v);
        v->tick += TICK;
    }
    act(p, v);
    plan(p, v);
}

static void power(nh_part *p, void *state, bool on) {
    servo *v = state;
    if (!on)
        return;
    double end = nh_param(p, PARAM_STOPS) / 2 * DEGREE, from = nh_param(p, PARAM_ANGLE) * DEGREE;
    nh_inertia(p, PIN_OUT, nh_param(p, PARAM_INERTIA));
    nh_stops(p, PIN_OUT, -end - from, end - from);
    v->tick = nh_now(p) + TICK;
    act(p, v);
    plan(p, v);
}

const nh_model sg90 = {
    .name = "sg90",
    .state_size = sizeof(servo),
    .power = power,
    .wake = wake,
    .edge = edge,
};
