/* nh_bodies.h - bodies on joints: a tree of links that turn, slide and fall.
 *
 * Knows nothing of parts and nets. Whoever steps it gives the torque of each motor and
 * gets back angles and speeds. Pure functions of their arguments: the machine is a
 * constant table, what changes is one block without pointers that can be copied and
 * continued elsewhere. No memory of its own, the same bytes in every run.
 *
 * Units are SI. "Torque" is a force in newtons and "angle" a way in metres when the
 * joint is a slide. Quaternions are w x y z.
 *
 * One step is semi-implicit: speeds first, then positions with the new speeds.
 * Damping, springs, dry friction, stops and the elasticity of gears are taken at the
 * end of the step and solved for together, so that none of them can blow up, whatever
 * the step. A joint that dry friction holds creeps by NH_CREEP at most.
 *
 * Pads that touch a block are springs of their own with dry friction. How hard they
 * hold sideways follows the force across of the step before. A step needs 500 KB of stack.
 */
#ifndef NH_BODIES_H
#define NH_BODIES_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define NH_LINKS 64
/* rad/s or m/s: below this speed dry friction grows in proportion to it */
#define NH_CREEP 1e-6
/* Pads that touch something at the same time. */
#define NH_TOUCHING 32
/* Rods, and joints whose belt runs over others. */
#define NH_TIES 40
/* Joints that a belt runs over between its motor and the joint that it moves. */
#define NH_OVER 2

typedef enum { NH_FIXED, NH_HINGE, NH_SLIDE, NH_FREE } nh_joint;

/* A body and the joint that holds it. */
typedef struct nh_link {
    int parent; /* a link before this one, or -1: the world */
    nh_joint joint;
    /* Where this link stands in its parent when the joint is at `zero`; for NH_FREE where
     * it starts. */
    double at[3], turn[4];
    double axis[3]; /* unit vector in the frame of this link, through its origin */
    double zero;
    double mass, centre[3]; /* in the frame of this link */
    double inertia[6];      /* about the centre, along the axes of this link: xx yy zz xy xz yz */

    double damping;  /* N m s */
    double friction; /* N m, dry */
    double spring, rest;
    /* There is a stop at either end when lower < upper. */
    double lower, upper, stop_stiffness, stop_damping;

    /* The motor, if any. Its shaft turns `ratio` times as far as the joint; negative:
     * the other way round. 0: no motor. */
    double ratio;
    double shift; /* where the shaft stands when the joint is at 0, rad */
    double rotor; /* kg m2 of all that turns with the shaft, at the shaft */
    /* N m, dry, and N m s of the same, before the gear, but as seen at the joint. */
    double rotor_friction, rotor_damping;
    /* Part of the power that arrives, up to 1: from the motor to the joint, and back. Below
     * 0 back the gear locks itself: the motor has to help to let a load down. */
    double efficiency, efficiency_back;
    /* Between rotor and joint, as seen at the joint. With stiffness 0 the gear is rigid
     * and has no play; otherwise the rotor moves by itself. */
    double stiffness, gear_damping, backlash; /* N m/rad; N m s; rad from end to end */
    /* A belt that runs over other joints, of links that carry this one: they turn the shaft as well, each by `by` of
     * what this joint would for the same angle. Only behind an elastic gear. 0: no such joint. */
    int over[NH_OVER];
    double by[NH_OVER];
} nh_link;

/* A ball on one link held at a distance from a ball on another: a spring that pushes and pulls. */
typedef struct nh_rod {
    int link[2];               /* -1: the world */
    double at[2][3];           /* in the frame of each link */
    double length;             /* m, when nothing pulls */
    double stiffness, damping; /* N/m, N s/m */
} nh_rod;

/* What can touch: a ball on a link, or with radius 0 a corner. It gives way like a spring, and
 * is the only thing that does. */
typedef struct nh_pad {
    int link;                  /* -1: the world, for the corner of something that stands still */
    double at[3], radius;      /* in the frame of the link */
    double friction;           /* force along the face for each newton across it */
    double stiffness, damping; /* N/m, N s/m */
} nh_pad;

/* What pads touch: a box or a cylinder, on a link or in the world. */
typedef struct nh_block {
    int link; /* -1: the world */
    double at[3], turn[4];
    double half[3]; /* of each edge; all 0: everything below the plane z = 0 */
    bool round;     /* a cylinder about z: half[0] and half[1] are both its radius */
} nh_block;

typedef struct nh_machine {
    int links;
    const nh_link *link;
    double gravity[3]; /* m/s2, such as 0 0 -9.81 */
    int pads;
    const nh_pad *pad;
    int blocks;
    const nh_block *block;
    /* For each pad and block, pad * blocks + block: what counts there instead of the friction of the pad. NULL:
     * nothing. */
    const double *friction;
    int rods;
    const nh_rod *rod;
} nh_machine;

/* Something in the way of a joint, between its link and what carries that: a spring without a loss, which the joint
 * reaches at `angle`. */
typedef struct nh_thing {
    double angle;
    int side;         /* 1: it holds the joint above that angle, -1: below, 0: nothing is there */
    double stiffness; /* N/m */
    double lever;     /* m from the axis to where it lies; 1 of a slide */
} nh_thing;

typedef struct nh_link_state {
    double angle, speed;             /* of the joint, counted on over full turns */
    double rotor_angle, rotor_speed; /* divided by the ratio */
    double at[3], turn[4];           /* of a free link in the world */
    double velocity[3], spin[3];     /* of its origin, along the world; about its own axes */

    double rotor;              /* kg m2 at the shaft */
    double motor;              /* N m at the shaft */
    double block;              /* N m of friction added from outside */
    double force[3], point[3]; /* push along the world at a point of the link */
    double moment[3];          /* along the world */
    double twist;              /* N m from outside about the axis of the joint, which turns with the link */
    double load, load_at[3];   /* kg at a point of the link */
    nh_thing thing;
    double pinched;                 /* N on that in the last step */
    double stopped, rubbed, passed; /* N m in the last step: of the stop, of friction, of the gear on the joint */
    double given;                   /* what the rotor had left for the gear */
} nh_link_state;

typedef struct nh_bodies {
    int links;
    uint32_t unsolved;    /* steps whose equations were not solved to the end, or with more than NH_TOUCHING contacts */
    nh_link_state link[]; /* behind them the forces of the pads, then those of the rods */
} nh_bodies;

size_t nh_bodies_size(const nh_machine *m);

/* What is wrong with the table, or NULL. */
const char *nh_bodies_check(const nh_machine *m);

/* All joints at 0, or at the stop that is nearest to it; at rest. */
void nh_bodies_start(const nh_machine *m, nh_bodies *b);

/* Moves on by some seconds, usually 1e-4 to 1e-3. */
void nh_bodies_step(const nh_machine *m, nh_bodies *b, double seconds);

/* N that pulled at a rod in the last step; less than 0: that pushed. */
double nh_bodies_rod(const nh_machine *m, const nh_bodies *b, int rod);

/* How long the next step may be, `longest` at most, to follow the blow on what lies in the way of a joint. */
double nh_bodies_fine(const nh_machine *m, const nh_bodies *b, double longest);

/* Puts a joint somewhere, its rotor with it. */
void nh_bodies_place(const nh_machine *m, nh_bodies *b, int link, double angle, double speed);

/* Puts a free link somewhere in the world, at rest. */
void nh_bodies_put(const nh_machine *m, nh_bodies *b, int link, const double at[3], const double turn[4]);

/* ---------------------------- what acts from now on, until it is said otherwise */

void nh_bodies_motor(nh_bodies *b, int link, double newton_metres); /* at the shaft */
/* What turns with the shaft, if that is known only now: in place of `rotor` in the table. Behind an elastic
 * gear more than 0. */
void nh_bodies_rotor(nh_bodies *b, int link, double kgm2);
/* Something jams the joint until so much acts on it, NH_JAMMED: whatever does; 0 frees it. */
#define NH_JAMMED 1e9
void nh_bodies_block(nh_bodies *b, int link, double newton_metres);
void nh_bodies_push(nh_bodies *b, int link, const double force[3], const double point[3], const double moment[3]);
/* A hand that turns the link about the axis of its joint, or pulls it along a slide; what carries the link
 * feels it, too. */
void nh_bodies_twist(nh_bodies *b, int link, double newton_metres);
void nh_bodies_load(nh_bodies *b, int link, double mass, const double at[3]);
void nh_bodies_pinch(nh_bodies *b, int link, const nh_thing *thing);

/* --------------------------------------------------------------- questions */

/* The shaft of the motor. */
void nh_bodies_shaft(const nh_machine *m, const nh_bodies *b, int link, double *angle, double *speed);

/* What a motor feels in the coming step, for a circuit that takes many small ones meanwhile: in a
 * step of `seconds` its shaft gets faster by seconds * (acceleration + torque / inertia), whatever
 * else moves, rubs or stands at a stop. A joint that dry friction holds has a huge inertia. A circuit
 * that goes along like this and then gives the mean of its torques to nh_bodies_motor meets the
 * shaft at the same speed after the step. Room for as many numbers as there are links; inertia
 * 0 where there is no motor. */
void nh_bodies_feel(const nh_machine *m, const nh_bodies *b, double seconds, double *inertia, double *acceleration);

/* The same as a shaft on its own, lent to a circuit for a step: it starts with this angle and speed, has this
 * inertia with its rotor in it, and besides the motor this torque acts on it all the time. When the step is
 * over, the circuit says how fast its shaft turns, and before nh_bodies_step the motor gets the mean of what
 * the circuit did to it. Room for as many as there are links; inertia 0 where there is no motor.
 *
 * `load` and `load_inertia` are what gears feel whose friction grows with their load: without the blow of a stop of the
 * link itself, which is hundreds of Nm for a moment and goes into the frame, but with the force that leans on the stop.
 * Nor is that a load which brings a joint to rest: a hand that holds it, or dry friction.
 */
typedef struct {
    double angle, speed, inertia, torque, load_inertia, load;
} nh_lent;
void nh_bodies_lend(const nh_machine *m, const nh_bodies *b, double seconds, nh_lent *out);
void nh_bodies_take(nh_bodies *b, double seconds, int link, const nh_lent *lent, double speed);

/* Force on a pad in the last step, along the world, N: from one block, or from all with block -1. */
void nh_bodies_touch(const nh_machine *m, const nh_bodies *b, int pad, int block, double force[3]);
/* How hard the two pressed on each other in the last step, without what rubbed, N. */
double nh_bodies_press(const nh_machine *m, const nh_bodies *b, int pad, int block);

/* Where a link is and how it stands, in the world. All links: room for as many. */
void nh_bodies_poses(const nh_machine *m, const nh_bodies *b, double (*at)[3], double (*turn)[4]);

/* Acceleration of the joints, as if there were neither dry friction nor stops nor losses
 * in gears, and nothing touched. Free links have six numbers, others one, fixed ones none, a rotor that moves by
 * itself one more behind its joint; returns how many. A free link: origin along the
 * world, then spin about its own axes. */
int nh_bodies_acceleration(const nh_machine *m, const nh_bodies *b, double *out);

/* Kinetic and potential energy, J. The latter is 0 with all masses at the origin. */
void nh_bodies_energy(const nh_machine *m, const nh_bodies *b, double *kinetic, double *potential);

#endif
