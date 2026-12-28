/* nh_watched.c - see nh_watched.h. crates/nihilo-motion/src/watched.rs does the same to the bit. */
#include "nh_watched.h"

#include <stddef.h>

#define COPPER 0.00393 /* 1/K: resistance of a winding */

static double within(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

/* What the order asks for, less what the joint does not give at that speed. */
static double asked(const nh_watched *j, const nh_order *o, double angle, double speed) {
    double most = o->limit < j->most ? o->limit : j->most;
    double torque = within(o->kp * (o->position - angle) + o->kd * (o->speed - speed) + o->torque, -most, most);
    double far = speed < 0 ? -speed : speed;
    return torque * speed > 0 ? torque * within((j->fast - far) * 10 / j->fast, 0, 1) : torque;
}

double nh_watched_step(const nh_watched *j, nh_watched_state *s, const nh_order *order, double angle, double speed,
                       double volts, double around, double seconds) {
    if (order || s->kept) {
        /* A step without an order goes on with the last one. */
        s->late[s->next] = order ? *order : s->late[(s->next + NH_ORDERS - 1) % NH_ORDERS];
        s->next = (s->next + 1) % NH_ORDERS;
        s->kept += s->kept < NH_ORDERS;
        s->silent = order ? 0 : s->silent + seconds;
    }
    if (s->kept && s->lost == 0)
        s->lost = volts < j->low ? 1 : s->silent > j->patience ? 2 : 0;

    double torque = 0;
    int works = s->awake >= j->wakes && s->lost != 1;
    /* Whose brake has not let go yet need not wait for it. */
    if (s->awake < j->parts || (s->lost == 1 && s->powerless >= j->drops)) {
        torque = -j->shorted * speed;
    } else if (works) {
        if (s->lost == 2) {
            torque = -j->damping * speed;
        } else {
            double late = within(j->delay / seconds, 0, NH_ORDERS - 2);
            int whole = (int)late;
            int newer = whole < s->kept ? whole : s->kept - 1, older = whole + 1 < s->kept ? whole + 1 : s->kept - 1;
            /* The older one still acts for a part of the step. */
            double part = late - whole;
            torque = (1 - part) * asked(j, &s->late[(s->next + 2 * NH_ORDERS - 1 - newer) % NH_ORDERS], angle, speed) +
                     part * asked(j, &s->late[(s->next + 2 * NH_ORDERS - 1 - older) % NH_ORDERS], angle, speed);
        }
        double able = j->able * within((j->hot - (around + s->body + s->copper)) / (j->hot - j->warm), 0, 1);
        torque = within(torque, -able, able);
    }
    if (s->kept)
        s->awake += seconds;
    if (s->lost == 1)
        s->powerless += seconds;
    s->torque = torque;

    /* What the brake takes stays in the motor. */
    double lost = j->ohms * torque * torque * (1 + COPPER * (around + s->body + s->copper - 25));
    double watts = works ? j->idle + lost + torque * speed : j->rest;
    s->amps = volts > 0 ? watts / volts : 0;
    if (!works)
        lost = -torque * speed;
    s->copper = (s->copper + seconds / j->follows * lost * j->winding) / (1 + seconds / j->follows);
    s->body = (s->body + seconds / j->holds * lost) / (1 + seconds / (j->holds * j->housing));
    return torque;
}

int nh_watched_believable(const nh_watched *j, const nh_watched_state *s, double around) {
    return s->lost != 1 && s->awake >= j->wakes && around + s->body + s->copper <= j->warm;
}
