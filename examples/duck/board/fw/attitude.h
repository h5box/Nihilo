/* Which way is up, from what an inertial sensor feels, for a body that walks.
 *
 * Axes of the duck: x ahead, y to its left, z up. The board stands upright in it, the side with the parts ahead, the
 * edge with the plugs of the right leg up; attitude.c turns what the sensor says accordingly. */
#ifndef ATTITUDE_H
#define ATTITUDE_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    float up[3];      /* the direction of up in the axes of the body, 1 long */
    float turning[3]; /* degrees a second about them */
    float roll;       /* degrees about x, positive when the left side rises */
    float pitch;      /* degrees about y, positive when the nose sinks */
    bool still;       /* it has not moved for half a second */
} attitude;

/* `up0`: what `up` was before any correction while the duck stood level, or three zeros. `bias0`: what the gyroscope
 * was wrong by when it was last measured, rad/s, or three zeros, if nobody knows: then the first three seconds of rest
 * tell. */
void attitude_start(const float up0[3], const float bias0[3]);
/* One sample: acceleration in g and turning in degrees a second as the sensor gives them, and the time since the last.
 */
void attitude_step(const float g[3], const float dps[3], float seconds);
const attitude *attitude_now(void);
/* From the axes of the sensor to those of the duck, without any correction */
void attitude_axes(const float sensor[3], float duck[3]);
/* What the gyroscope is wrong by; false: the duck has not rested yet, so that nobody knows it about the upright. */
bool attitude_bias(float bias0[3]);

float root(float x);

#endif
