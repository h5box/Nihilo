/* nh_reduced.h - a driven joint without its circuit and firmware: what is left of a motor, its
 * board and its position loop when only the torque matters. Fitted to runs of the whole
 * thing by nihilo_motion::reduced, which also says how far the two are apart.
 *
 * Everything as seen at the joint, SI. Pure functions of their arguments; the state is a block
 * without pointers, all zero at the start: the first step takes the angle where the joint stands for its target.
 */
#ifndef NH_REDUCED_H
#define NH_REDUCED_H

#define NH_LATE 128 /* steps that a command can be late */

/* A limit of 0 is none. */
typedef struct nh_reduced {
    double kp, kd; /* N m per rad, N m s: torque = kp (target - angle) - kd speed */
    /* Not 0: the error sets the duty of a bridge and nothing controls the current. Then the
     * stiffness follows the supply, and both fall while the winding is warm. */
    int open;
    double delay;       /* s from a command to its effect; not more than NH_LATE - 2 steps */
    double rate;        /* rad/s: the target follows the command at most so fast */
    double change;      /* rad/s2: how fast that rate itself may change, up and down again before the end */
    double lag;         /* s, time constant of the torque behind what is asked for */
    double most;        /* N m that the board allows */
    double stall, free; /* what the supply allows: N m at rest, falling to 0 at `free` rad/s */
    double warming;     /* K/s per (N m)^2 while cold */
    double cooling;     /* 1/s */
} nh_reduced;

typedef struct nh_reduced_state {
    double late[NH_LATE]; /* commands, the newest at `next` - 1 */
    int next;
    int begun;
    double target, target_speed, torque;
    double warm; /* K above the surroundings */
} nh_reduced_state;

/* The torque for the coming step of `seconds`, which stays the same from call to call. `supply` is the
 * voltage as a share of the one that the joint was fitted at. The values belong to steps as long as those of the
 * runs they were fitted to. */
double nh_reduced_step(const nh_reduced *j, nh_reduced_state *s, double command, double angle, double speed,
                       double supply, double seconds);

#endif
