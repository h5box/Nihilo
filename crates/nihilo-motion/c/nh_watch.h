/* nh_watch.h - a machine whose joints are a few numbers each, only to be looked at.
 *
 * Bodies, what each joint gives by its numbers, what its orders say, the volts at the end of each cable and the
 * time that an order is under way. It knows no firmware, no circuit and no fault, and proves nothing: what a joint does
 * beyond the numbers that it is made of is said, for the full simulation of that joint to look at.
 *
 * Pure functions of their arguments. The machine is a constant table; what changes is one block without pointers. No
 * memory of its own, no system. Units are SI. One step costs some microseconds for each joint. */
#ifndef NH_WATCH_H
#define NH_WATCH_H

#include "motion.h"
#include "nh_bodies.h"
#include "nh_reduced.h"

#define NH_WATCHED 64 /* joints, and boards */

typedef struct nh_watch_joint {
    nh_reduced numbers; /* torque of the motor as seen at the joint; what the gear takes of it stands with the bodies */
    int link;
    int board;            /* that feeds it, or -1 */
    double start;         /* where it stands at first */
    motion_limits limits; /* of the way to a goal */
    double inertia;       /* kg m2: its orders give the torque that speeds this up ahead */
    bool weight;          /* and the torque that holds up what hangs on it */
    int every;            /* steps from one order to the next */
    double volts;         /* at which its numbers were found */
    double copper, idle;  /* W for one (N m)^2; W */
    bool stops;           /* the emergency stop takes its power away */
    double brake;         /* N m s of what brakes it then, such as shorted windings */
    /* Within these its numbers were found. 0: nobody has said it. */
    double torque, speed, low, high;
} nh_watch_joint;

/* A board behind a cable. The one that feeds it stands before it; -1: it is a source of so many volts. */
typedef struct nh_watch_board {
    int before;
    double ohms, volts;
} nh_watch_board;

typedef struct nh_watch {
    const nh_machine *machine;
    int joints;
    const nh_watch_joint *joint;
    int boards;
    const nh_watch_board *board;
    double step; /* s, usually 1e-3 */
} nh_watch;

/* What a joint can be beyond. */
typedef enum { NH_BEYOND_TORQUE, NH_BEYOND_SPEED, NH_BEYOND_VOLTS, NH_BEYONDS } nh_beyond;

typedef struct nh_watch_beyond {
    double worst;       /* times what its numbers were made for; 0: never beyond */
    double first, most; /* s: when that began, and when it was worst */
} nh_watch_beyond;

typedef struct nh_watch_joint_state {
    nh_reduced_state inside;
    motion_way way;
    double begun; /* s, of the way */
    float target;
    double place, speed, ahead; /* the last order: rad, rad/s, N m */
    bool led;                   /* its orders come from nh_watch_lead() */
    double torque, volts, amps;
    nh_watch_beyond beyond[NH_BEYONDS];
} nh_watch_joint_state;

typedef struct nh_watch_state {
    uint64_t steps;
    bool stopped;
    double board[NH_WATCHED]; /* V */
    double amps;              /* of all sources */
    nh_watch_joint_state joint[NH_WATCHED];
    nh_bodies bodies; /* and its links behind it */
} nh_watch_state;

size_t nh_watch_size(const nh_watch *w);

/* What is wrong with the table, or NULL. */
const char *nh_watch_check(const nh_watch *w);

void nh_watch_start(const nh_watch *w, nh_watch_state *s);
double nh_watch_time(const nh_watch *w, const nh_watch_state *s);

/* All joints on their way to a goal, where they arrive together; what is no number leaves a joint as it is. */
void nh_watch_go(const nh_watch *w, nh_watch_state *s, const double *goals);
/* One joint gets a place and a speed as its next order, as from a gait that something else has worked out. */
void nh_watch_lead(const nh_watch *w, nh_watch_state *s, int joint, double place, double speed);
/* The emergency stop. Once it is let go the joints hold where they are then. */
void nh_watch_stop(const nh_watch *w, nh_watch_state *s, bool pressed);
/* N along the world on a point of a link, m, until it is said otherwise. */
void nh_watch_push(nh_watch_state *s, int link, const double force[3], const double point[3]);

void nh_watch_step(const nh_watch *w, nh_watch_state *s);

/* Everything that a page shows, as one row of numbers: NH_WATCH_HEAD, then NH_WATCH_LINK for each link of the bodies,
 * then NH_WATCH_JOINT for each joint.
 * Head: time; volts of the first source; amperes of all; 1 while stopped; the joint that was beyond its numbers first,
 * or -1; by what of nh_beyond; and since which second. Link: x y z, w x y z. Joint: angle, speed, torque, torque as a
 * share of the most, K of the winding, volts. */
enum { NH_WATCH_HEAD = 7, NH_WATCH_LINK = 7, NH_WATCH_JOINT = 6 };
int nh_watch_row(const nh_watch *w);
void nh_watch_tell(const nh_watch *w, const nh_watch_state *s, float *row);

#endif
