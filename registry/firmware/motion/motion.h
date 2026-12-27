/* motion.h - how a joint gets from where it is, moving as it does, to a place where it rests, within
 * limits of speed, acceleration and jerk; and several joints so that they arrive together.
 *
 * Units are yours, as long as they agree: radians, rad/s, rad/s2, rad/s3 or steps. A way is computed
 * once, with some 200 square roots for each joint, and read as often as the controller wants:
 *
 *     motion_together(ways, now, goals, limits, 6);          when a goal comes
 *     state = motion_at(&ways[i], seconds since then);       a thousand times a second
 *
 * A new goal may come at any time: `now` is then what motion_at() has just said. */
#ifndef MOTION_H
#define MOTION_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float position, velocity, acceleration;
} motion_state;

/* All above 0. */
typedef struct {
    float velocity, acceleration, jerk;
} motion_limits;

typedef struct {
    motion_state from;
    float to;
    float seconds; /* until it rests */
    /* Speed up, go on, slow down: three pieces, one, three, each with the same jerk throughout. */
    float piece[7], jerk[7];
    float rounding; /* what single precision leaves between the end and `to` */
} motion_way;

/* The fastest way of this kind: the acceleration passes through 0 between speeding up and slowing
 * down. From rest no way is faster. For a goal that comes while it moves, one in fifty takes more than a
 * thousandth longer than the fastest there is, and the worst that was found 28 %. */
void motion_plan(motion_way *w, motion_state from, float to, const motion_limits *l);
/* All arrive when the slowest does; the others go slower. One that is so fast that it has to brake
 * and is then where it should be waits there for the others. */
void motion_together(motion_way *w, const motion_state *from, const float *to, const motion_limits *l, int joints);
/* The same, but no sooner than after `least` seconds: for joints that are planned in several places. */
void motion_together_in(motion_way *w, const motion_state *from, const float *to, const motion_limits *l, int joints,
                        float least);
/* The same in steps, for a loop that cannot wait half a millisecond for each joint: some 20 us each on an STM32G4 at
 * 170 MHz. What is given to motion_begin() has to stay until motion_go_on() says false: `w` is ready then. */
typedef struct {
    motion_way *w;
    const motion_state *from;
    const float *to;
    const motion_limits *l;
    int joints, joint;
    uint8_t stage, halvings;
    float longest, low, high, far, way;
} motion_work;
void motion_begin(motion_work *k, motion_way *w, const motion_state *from, const float *to, const motion_limits *l,
                  int joints, float least);
bool motion_go_on(motion_work *k);
/* To rest as fast as the limits allow, wherever that is; `to` tells it. */
void motion_stop(motion_way *w, motion_state from, const motion_limits *l);

/* Before 0 it is where it began, after `seconds` it rests at `to`. */
motion_state motion_at(const motion_way *w, float seconds);

#endif
