/* nh_reduced.c - see nh_reduced.h. crates/nihilo-motion/src/reduced.rs does the same to the bit. */
#include "nh_reduced.h"

#define COPPER 0.00393 /* 1/K: resistance of a winding */

static double within(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

/* Moves the target towards `to` for some seconds and returns its mean way from `from`, times the
 * seconds. */
static double follow(double *target, double to, double from, double rate, double seconds) {
    double way = to - *target, begun = *target - from;
    if (rate > 0) {
        double needs = (way < 0 ? -way : way) / rate;
        if (needs >= seconds) {
            double gone = way < 0 ? -rate * seconds : rate * seconds;
            *target += gone;
            return (begun + gone / 2) * seconds;
        }
        *target = to;
        return (begun + way) * seconds - way * needs / 2;
    }
    *target = to;
    return (begun + way) * seconds;
}

double nh_reduced_step(const nh_reduced *j, nh_reduced_state *s, double command, double angle, double speed,
                       double supply, double seconds) {
    if (!s->begun) {
        for (int i = 0; i < NH_LATE; i++)
            s->late[i] = angle;
        s->target = angle;
        s->begun = 1;
    }
    s->late[s->next] = command;
    double steps = within(j->delay / seconds, 0, NH_LATE - 2);
    int whole = (int)steps;
    double newer = s->late[(s->next - whole + NH_LATE) % NH_LATE];
    double older = s->late[(s->next - whole - 1 + NH_LATE) % NH_LATE];
    /* The older command still acts for a part of the step. The torque is that of the mean target. */
    double old = (steps - whole) * seconds, from = s->target;
    double mean = follow(&s->target, older, from, j->rate, old);
    mean += follow(&s->target, newer, from, j->rate, seconds - old);
    s->next = (s->next + 1) % NH_LATE;

    double cold = 1 / (1 + COPPER * s->warm);
    double asked = j->kp * (from + mean / seconds - angle);
    if (j->open)
        asked = (asked * supply - j->kd * speed) * cold;
    else
        asked -= j->kd * speed;
    if (j->most > 0)
        asked = within(asked, -j->most, j->most);
    if (j->stall > 0) {
        /* A warm winding lets less current through, and the voltage that the speed induces stays. */
        double at_rest = j->stall * supply;
        double lost = j->free > 0 ? j->stall / j->free * speed : 0;
        asked = within(asked, (-at_rest - lost) * cold, (at_rest - lost) * cold);
    }
    s->torque += (asked - s->torque) * (seconds / (seconds + j->lag));

    double heat = j->warming * s->torque * s->torque * (1 + COPPER * s->warm);
    s->warm = (s->warm + seconds * heat) / (1 + seconds * j->cooling);
    return s->torque;
}
