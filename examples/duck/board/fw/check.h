/* Whether the sensor is good and what its gyroscope is wrong by: found out while the board lies or stands still for
 * three seconds, and with three quarter turns by hand.
 *
 * The maker names no largest error, only the usual one (ST DS13510, table 3 and 4.6.2: 1 degree a second is the
 * standard deviation of many sensors). So every board measures its own. Units and axes of the sensor: g, degrees a
 * second. */
#ifndef CHECK_H
#define CHECK_H

#include <stdbool.h>

#define CHECK_MOST 10.0f    /* degrees a second about an axis: ten times the usual. Who is wrong by more is broken */
#define CHECK_MOST_G 0.045f /* what the weight may be wrong by along an axis: nearly four times the usual */

typedef enum {
    CHECK_NOTHING,
    CHECK_MOVED,      /* half a minute, and no three seconds of rest in it */
    CHECK_BAD,        /* wrong by too much, or a turn by hand is not what the weight says */
    CHECK_RESTED,     /* it is good at rest: check_rate() and check_force() are the means */
    CHECK_TURNED,     /* a quarter turn, and it was told right */
    CHECK_ALL_TURNED, /* about each of its axes: the sensor is good */
} check_event;

void check_rest(void); /* waits for three seconds of rest, and measures them */
void check_turns(
    void); /* after CHECK_RESTED: compares every quarter turn with the weight, for a minute after the last */
check_event check_step(const float g[3], const float dps[3], float seconds);
const float *check_force(void);
const float *check_rate(void);

#endif
