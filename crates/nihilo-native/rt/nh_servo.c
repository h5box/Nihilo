/* nh_servo.c - see nh_servo.h. */
#include "nh_servo.h"

#include "nh_math.h"
#include <math.h>
#include <stdbool.h>
#include <stddef.h>

#define COPPER 0.00393 /* 1/K: resistance of a winding */
#define TURN 6.28318530717958647693
#define STANDS 0.1 /* rad/s: slower than that, a servo counts itself as blocked */

static double within(double x, double most) {
    return x > most ? most : x < -most ? -most : x;
}

/* Of a position, in whole steps. */
static double seen(const nh_servo *j, double angle) {
    return floor(angle * j->steps / TURN + 0.5);
}

/* The place it steers to goes to the goal as fast as speed and acceleration allow, and stops there. */
static void go_on(const nh_servo *j, nh_servo_state *s) {
    const double left = s->goal - s->place, change = j->rises * j->beat;
    if (change <= 0) {
        s->pace = within(left, j->fast * j->beat) / j->beat;
    } else {
        /* In so many whole beats it can still stop. */
        const double way = fabs(left) / (change * j->beat), n = floor(sqrt(0.25 + 2 * way) - 0.5);
        const double pace = fmin((way / (n + 1) + n / 2) * change, j->fast);
        s->pace += within(copysign(pace, left) - s->pace, change);
    }
    s->place += s->pace * j->beat;
}

static void look(const nh_servo *j, nh_servo_state *s, double angle, double speed, double around) {
    s->stands = fabs(s->share) >= j->blocked && fabs(speed) < STANDS ? s->stands + j->beat : 0;
    /* One look more than fits. */
    if (s->stands > j->patience + j->beat / 2)
        s->tired = 1;
    if (!s->ordered || around + s->body > j->hot) {
        s->share = 0;
        s->place = angle;
        s->pace = 0;
        return;
    }
    go_on(j, s);
    const double off = seen(j, s->place) - seen(j, angle);
    double share = off * TURN / j->steps * j->gain;
    if (s->place == s->goal && fabs(off) <= j->dead)
        share = 0;
    else if (off != 0 && fabs(share) < j->least)
        share = copysign(j->least, off);
    s->share = within(share, s->tired ? fmin(j->most, j->holds) : j->most);
}

/* N m that dry friction holds at most. `motor` and `load` press on the gears from both sides, positive the same way. */
static double rubs(const nh_servo *j, double motor, double load, double speed) {
    const double most =
        j->friction + fabs(load * j->by_load - motor * j->by_motor) + j->gear * nh_pow(fabs(motor), 1.5);
    double still = j->still + fabs(load * j->still_by_load - motor * j->still_by_motor);
    if (motor * load < 0)
        still += fabs(load) < fabs(motor) ? j->still_by_load2 * load * load : j->still_by_motor2 * motor * motor;
    return most + still * nh_exp(-nh_pow(fabs(speed) / j->slow, j->steep));
}

double nh_servo_step(const nh_servo *j, nh_servo_state *s, const double *goal, const nh_lent *shaft, double volts,
                     double around, double seconds) {
    const bool runs = volts >= j->low;
    if (goal && runs) {
        s->goal = floor(*goal * j->steps / TURN + 0.5) * TURN / j->steps;
        if (!s->ordered)
            s->place = shaft->angle;
        s->ordered = 1;
        s->tired = 0;
    }
    if (!runs) {
        s->lost |= s->ordered;
        s->ordered = 0;
        s->share = 0;
    }
    s->since += seconds;
    if (runs && s->since >= j->beat * (1 - 1e-6)) {
        s->since -= j->beat;
        look(j, s, shaft->angle, shaft->speed, around);
    }

    const bool drives = runs && s->ordered && around + s->body <= j->hot;
    const double ohms = j->ohms * (1 + COPPER * (around + s->copper - 25));
    const double open = drives ? 1 / ohms : 0, drive = j->kt * s->share * volts * open, brake = j->kt * j->kt * open;
    const double dry = rubs(j, drive - brake * shaft->speed, shaft->load, shaft->speed);
    const double mass = shaft->inertia / seconds, push = mass * shaft->speed + drive + shaft->torque;
    const double speed = fabs(push) <= dry ? 0 : copysign(fabs(push) - dry, push) / (mass + brake + j->viscous);
    s->torque = mass * (speed - shaft->speed) - shaft->torque;

    const double amps = (s->share * volts - j->kt * speed) * open;
    s->amps = (runs ? j->idle : 0) + s->share * amps;
    const double flows = (s->copper - s->body) / j->follows;
    s->copper += (amps * amps * ohms - flows) * seconds / j->winding;
    s->body += (flows - s->body / j->surrounds) * seconds / j->housing;
    return speed;
}

int nh_servo_believable(const nh_servo *j, const nh_servo_state *s, double around) {
    return s->ordered && !s->lost && around + s->body <= j->hot;
}
