/* so101.c - the bodies of the arm on the shafts of its servos.
 *
 * The shafts are where the joints are. Every millisecond the engine says how each joint would move if
 * its motor gave nothing more, and what inertia the motor feels; that goes to the shaft as a torque
 * and an inertia. What the shaft did with it says what the servo gave, and through that the joints
 * feel each other, a millisecond late. */
#include "nh_model.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

#include "arm.h"

enum { JOINTS = sizeof JOINT / sizeof *JOINT, LINKS = sizeof machine_link / sizeof *machine_link };

#define RADIANS (3.14159265358979323846 / 180)
/* The servos look at their shafts on every full millisecond; just before that they hear of it. */
#define FIRST (NH_MS - 10 * NH_US)

/* A hand: how stiff and strong it holds a joint, how fast it leads it, and how far it stays off the
 * stops. A person's choices, not measured on one. */
#define HAND_STIFF 30.0   /* Nm/rad */
#define HAND_DAMPING 1.0  /* Nm s/rad */
#define HAND_STRENGTH 5.0 /* Nm */
#define HAND_SPEED 1.5    /* rad/s */
#define HAND_OFF 0.03     /* rad */

typedef struct joint {
    double from;    /* rad: there the shaft counts from 0 */
    double inertia; /* what the motor feels, its own rotor included, kg m2 */
    double faster;  /* what the joint does without the motor, rad/s2 */
    double speed;   /* of the shaft when it was told that */
    double motor;   /* mean torque of the servo since then, N m */
    double led;     /* rad: where a hand has it */
} joint;

typedef struct arm {
    nh_time looked, report;
    joint joint[JOINTS];
    double held; /* s since a hand came */
    bool back;   /* the hand leads to the lower ends */
} arm;

static const int SHAFT[JOINTS] = {PIN_PAN, PIN_LIFT, PIN_ELBOW, PIN_WRIST, PIN_ROLL, PIN_GRIP};
static const int START[JOINTS] = {PARAM_PAN, PARAM_LIFT, PARAM_ELBOW, PARAM_WRIST, PARAM_ROLL, PARAM_GRIP};

static double angle_of(nh_part *p, const arm *a, int i) {
    return a->joint[i].from + nh_angle(p, SHAFT[i]);
}

static void say(nh_part *p, const arm *a) {
    char line[160];
    int n = snprintf(line, sizeof line, "%.3f", (double)nh_now(p) * 1e-12);
    for (int i = 0; i < JOINTS; i++)
        n += snprintf(line + n, sizeof line - (size_t)n, " %.3f",
                      floor(angle_of(p, a, i) / RADIANS * 1000 + 0.5) / 1000);
    for (int i = 0; i < n; i++)
        nh_console(p, (uint8_t)line[i]);
    nh_console(p, '\n');
}

static void hand(nh_part *p, arm *a, nh_bodies *b, double step) {
    const double holds = nh_stimulus(p, STIM_HAND);
    bool there = true;
    a->held = holds > 0 ? a->held + step : 0;
    for (int i = 0; i < JOINTS; i++) {
        joint *j = &a->joint[i];
        const nh_link *l = &machine_link[JOINT[i]];
        const double angle = angle_of(p, a, i);
        if (holds == 0) {
            j->led = angle;
            continue;
        }
        const double low = l->lower + HAND_OFF, high = l->upper - HAND_OFF;
        const double to = a->held < holds ? (low + high) / 2 : a->back ? low : high;
        const double most = HAND_SPEED * step, moved = fmax(-most, fmin(most, to - j->led));
        j->led += moved;
        there &= moved == 0;
        const double pull = HAND_STIFF * (j->led - angle) + HAND_DAMPING * (moved / step - j->speed);
        nh_bodies_twist(b, JOINT[i], fmax(-HAND_STRENGTH, fmin(HAND_STRENGTH, pull)));
    }
    if (a->held >= holds && there)
        a->back = !a->back;
}

static void so101_wake(nh_part *p, void *state) {
    arm *a = state;
    double since = (double)(nh_now(p) - a->looked) * 1e-12, step = 1e-3;
    a->looked = nh_now(p);

    /* The engine keeps nothing from one look to the next. */
    nh_link link[LINKS];
    memcpy(link, machine_link, sizeof link);
    nh_machine m = machine;
    m.link = link;
    union {
        nh_bodies bodies;
        char room[sizeof(nh_bodies) + LINKS * sizeof(nh_link_state)];
    } now;
    for (int i = 0; i < JOINTS; i++) {
        nh_link *l = &link[JOINT[i]];
        l->rotor = nh_on_shaft(p, SHAFT[i]).inertia;
        /* The shaft stops at the ends of the travel. For the engine that would be a load, and a large one: the gears of
         * a servo would rub under it as they do under a weight. */
        l->lower = -1e6, l->upper = 1e6;
    }
    nh_bodies_start(&m, &now.bodies);
    for (int i = 0; i < JOINTS; i++) {
        joint *j = &a->joint[i];
        double speed = nh_speed(p, SHAFT[i]);
        if (j->inertia > 0)
            j->motor = j->inertia * ((speed - j->speed) / since - j->faster);
        j->speed = speed;
        nh_bodies_place(&m, &now.bodies, JOINT[i], angle_of(p, a, i), speed);
        nh_bodies_motor(&now.bodies, JOINT[i], j->motor);
    }
    hand(p, a, &now.bodies, step);
    nh_bodies_load(&now.bodies, GRIP_LINK, nh_stimulus(p, STIM_LOAD), GRIP_AT);

    double inertia[LINKS], faster[LINKS];
    nh_bodies_feel(&m, &now.bodies, step, inertia, faster);
    for (int i = 0; i < JOINTS; i++) {
        joint *j = &a->joint[i];
        j->inertia = inertia[JOINT[i]];
        j->faster = faster[JOINT[i]];
        nh_inertia(p, SHAFT[i], j->inertia - link[JOINT[i]].rotor);
        nh_torque(p, SHAFT[i], j->inertia * j->faster);
    }
    if (nh_stimulus(p, STIM_REPORT) > 0 && nh_now(p) >= a->report) {
        say(p, a);
        a->report = nh_now(p) + (nh_time)(nh_stimulus(p, STIM_REPORT) * NH_MS);
    }
    nh_wake_at(p, nh_now(p) + NH_MS);
}

static void so101_power(nh_part *p, void *state, bool on) {
    arm *a = state;
    if (!on)
        return;
    for (int i = 0; i < JOINTS; i++) {
        const nh_link *l = &machine_link[JOINT[i]];
        joint *j = &a->joint[i];
        j->from = nh_param(p, START[i]) * RADIANS;
        nh_stops(p, SHAFT[i], fmin(l->lower - j->from, 0), fmax(l->upper - j->from, 0));
    }
    a->looked = nh_now(p);
    nh_wake_at(p, nh_now(p) + FIRST);
}

const nh_model so101 = {
    .state_size = sizeof(arm),
    .power = so101_power,
    .wake = so101_wake,
};
