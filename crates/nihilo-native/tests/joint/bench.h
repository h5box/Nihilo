/* bench.h - a motor with its bridge, sensors, supply and load, for firmware/foc on the host.
 *
 * It shares nothing with the firmware: the phases are calculated one by one in the frame of
 * the stator, in double. The bridge is averaged over a period, with what dead time and
 * resistance take. All is in SI, angles of the rotor in rad. */
#ifndef BENCH_H
#define BENCH_H

#include "joint.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif

#define AGES 64 /* steps that the encoder can be late */
#define STEP 5e-6

typedef struct {
    /* Motor */
    double ohms, henries, kt; /* phase at 25 C; Nm per ampere of amplitude */
    int poles;
    double inertia, friction, viscous; /* of the rotor: kg m2, Nm, Nm s */
    double cogging;                    /* Nm */
    int cogs;                          /* per turn */
    /* Heat: each phase against the housing, the housing against the air. */
    double winding_k_w, winding_s, housing_k_w, housing_s, air;
    /* Bridge */
    double delay; /* periods until duties take effect */
    double hertz, dead_s, on_ohms, limit_amps;
    int counts;     /* of the timer over a duty of 1 */
    bool ground;    /* phase u touches ground */
    bool open;      /* phase v is not connected */
    double contact; /* ohms of the contacts of relays, in u and w only */
    /* Sensors */
    double amps_noise, amps_step, amps_zero[3], amps_gain[3];
    double encoder_age, encoder_noise, encoder_bent, encoder_at;
    int encoder_bits;
    bool encoder_back, encoder_gone;
    double slip; /* the magnet has turned on the shaft */
    /* Supply */
    double volts, supply_ohms;
    double farads;    /* three electrolytics of 100 uF and what is left of six ceramics at 24 V */
    double divider_s; /* of the divider and its capacitor, in front of the converter */
    bool gives_only;  /* takes nothing back */
    double most_amps; /* what it gives; 0: whatever is asked */
    /* Load, all at the joint: ratio, inertia, a torque and what a gear could lose is left out */
    double ratio, load_inertia, load_friction, load_torque;
    bool blocked;

    /* State */
    double i[3], angle, speed, bus, bus_seen, warm[3], housing;
    double late[AGES];
    unsigned at;
    bool rests; /* the firmware calls joint_rest() after its duties */
    joint_drive next, now;
    double torque; /* of the magnets, motor side */
    double highest_bus, highest_amps, hottest;
    bool tripped, asleep;
    uint64_t dice;
    double seconds;
} bench;

/* A motor of the size 5208 in a joint of 15:1 on 24 V; ideal says without noise, dead time,
 * offsets, friction and cogging. */
void bench_init(bench *b, bool ideal);
/* What fits to it. */
joint_config bench_config(const bench *b);
/* What a perfect calibration would find. */
joint_calibration bench_truth(const bench *b);
void bench_sense(bench *b, joint_sense *in);
/* One period of the PWM: sense, the firmware, and the motor until the next one. */
void bench_step(bench *b, joint *j);
/* The motor alone, with what `next` says. */
void bench_turn(bench *b);
void bench_run(bench *b, joint *j, double seconds);
/* Joint side. */
double bench_position(const bench *b);
double bench_random(bench *b); /* normal, variance 1 */

extern int failures;
/* What is not a number is between nothing. */
void expect(const char *what, double got, double low, double high);
#define BETWEEN(what, got, low, high) expect(what, got, low, high)
#define NEAR(what, got, want, share) near(what, got, want, share)
#define IS(what, got, want) near(what, (double)(got), (double)(want), 0)
void near(const char *what, double got, double want, double share);

/* In wire.c. */
void test_wire(void);
void test_node(void);
void test_flash(void);
void test_output(void);
void test_restore(void);
void test_any_frame(void);

#endif
