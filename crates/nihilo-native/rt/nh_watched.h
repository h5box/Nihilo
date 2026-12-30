/* nh_watched.h - a driven joint that is told angle, speed, torque and how stiff it shall be, without its circuit and
 * firmware: enough to watch how a machine moves, never to say that something passes. nihilo_motion::watched finds the
 * numbers in runs of the whole joint and says how far the two are apart.
 *
 * Rotor, gear and what rubs belong to the bodies (nh_bodies.h): the torque here is that of the motor. Everything as
 * seen at the joint, SI, temperatures in C. Pure functions of their arguments; the state is a block without pointers,
 * all zero at the start.
 */
#ifndef NH_WATCHED_H
#define NH_WATCHED_H

#define NH_ORDERS 8 /* steps that an order can be late, and two */

/* torque = kp (position - angle) + kd (speed - its speed) + torque, within +-limit. */
typedef struct nh_order {
    double position, speed, torque, limit, kp, kd;
} nh_order;

typedef struct nh_watched {
    double delay;        /* s from an order to its torque, not more than NH_ORDERS - 2 steps */
    double parts, wakes; /* s from the first order until its brake lets go, and until it pushes, up to 0.1 */
    double shorted;      /* N m s of the brake, before the first order and after the supply has been too low */
    double most;         /* N m that the firmware asks for at most */
    double able;         /* N m of the greatest current while the winding is colder than `warm` C; 0 at `hot` */
    double warm, hot;
    double fast;              /* rad/s from which on it does not push, fading over the last tenth */
    double low;               /* V below which it gives up; nothing brings it back */
    double drops;             /* s from then until its brake holds: nothing does meanwhile */
    double patience, damping; /* s without an order until it only damps, for good; N m s of that */
    double rest, idle;        /* W of the board before and after it is awake */
    double ohms;              /* W per (N m)^2 while cold: winding, transistors and wires */
    /* The housing of the motor: K/W to the air, J/K. The winding above that: K/W, s. */
    double housing, holds, winding, follows;
} nh_watched;

typedef struct nh_watched_state {
    nh_order late[NH_ORDERS]; /* the newest at `next` - 1 */
    int next, kept;
    int lost;             /* 1: the supply was too low, 2: silence */
    double awake, silent; /* s */
    double powerless;     /* s since the supply was too low */
    double torque, amps;  /* N m of the last step, and A from the supply, negative when it gives back */
    double body, copper;  /* K of the housing above the air and of the winding above the housing */
} nh_watched_state;

/* The torque for the coming step of `seconds`. `order`: what has come for it, NULL if nothing has. Angle and speed are
 * those of the shaft divided by the ratio, for there its encoder sits: with play in the gear the joint has others.
 * `around`: C. */
double nh_watched_step(const nh_watched *j, nh_watched_state *s, const nh_order *order, double angle, double speed,
                       double volts, double around, double seconds);

/* 0 while the joint does what it was not compared in or what it does not do well enough: before it is awake, after its
 * supply has been too low, for then its brake holds what hangs on it, and while its winding is so warm that it gives
 * less. */
int nh_watched_believable(const nh_watched *j, const nh_watched_state *s, double around);

#endif
