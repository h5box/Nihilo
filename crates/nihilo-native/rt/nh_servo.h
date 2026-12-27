/* nh_servo.h - a bus servo at a joint that hears a place alone, without its wire, bridge and firmware: enough to watch
 * how a machine moves, never to say that something passes. What rubs in its gears depends on what the motor and the
 * load press on them, so the bodies lend it their shaft for a step (nh_bodies.h) and it says how fast that turns
 * afterwards. nihilo_motion::servo holds the numbers.
 *
 * Everything as seen at the shaft, SI, temperatures in C. Pure functions of their arguments; the state is a block
 * without pointers, all zero at the start.
 */
#ifndef NH_SERVO_H
#define NH_SERVO_H

#include "nh_bodies.h"

typedef struct nh_servo {
    double kt;      /* V s, the same as N m/A before the gears take theirs */
    double ohms;    /* winding and bridge at 25 C */
    double viscous; /* N m s */
    /* Dry friction, N m: always, for each N m of the motor and for each of the load, and what comes on top while the
     * shaft stands or turns slower than `slow` rad/s (https://arxiv.org/abs/2410.08650, model M6). `gear` goes with the
     * power 1.5 of the motor's torque. */
    double friction, by_motor, by_load, still, still_by_motor, still_by_load, still_by_motor2, still_by_load2, slow,
        steep, gear;
    double gain;  /* share of the supply at the motor for 1 rad of error */
    double most;  /* that share at most */
    double fast;  /* rad/s of the place it steers to, on its way to the goal, */
    double rises; /* and rad/s2 */
    double steps; /* of its encoder for one turn */
    double dead;  /* steps beside the goal that do not bother it */
    double least; /* share at the motor for any error beyond that */
    double beat;  /* s from one look at all this to the next */
    double low;   /* V below which its electronics stand still */
    /* So large a share for so many seconds without turning, and it goes on with `holds` until the next order. */
    double blocked, patience, holds;
    double hot;                                  /* C of the case from which on it lets go */
    double idle;                                 /* A */
    double winding, follows, housing, surrounds; /* J/K and K/W to the case, J/K and K/W to the air */
} nh_servo;

typedef struct nh_servo_state {
    int ordered;              /* a goal has come */
    int lost;                 /* its supply was too low since */
    double goal, place, pace; /* rad, rad, rad/s: where to, and what it steers to now */
    double since, stands;     /* s since the last look, and blocked */
    int tired;                /* it was blocked for too long */
    double share;             /* of the supply at the motor */
    double torque;            /* N m of the motor behind its gears in the last step, */
    double amps;              /* and A from the supply, negative when it gives back */
    double copper, body;      /* K of winding and case above the air */
} nh_servo_state;

/* How fast the shaft turns at the end of the coming step of `seconds`, not longer than a beat, for nh_bodies_take().
 * `goal`: rad, what has come for it, NULL if nothing has. */
double nh_servo_step(const nh_servo *j, nh_servo_state *s, const double *goal, const nh_lent *shaft, double volts,
                     double around, double seconds);

/* 0 while it does what it was not compared in: before its first order, since its supply was too low, for then it
 * forgets what its registers were told, and while it is too hot. */
int nh_servo_believable(const nh_servo *j, const nh_servo_state *s, double around);

#endif
