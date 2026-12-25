/* From the results of the converter to what lies on the plate.
 *
 * A line is laid through the last 0.4 s, and its end is the weight now: an average would lag behind
 * while honey runs in. When the pouring stops, the line is flat, and right, after 0.4 s. How far
 * the results lie off the line tells a jar from a hand. */
#ifndef SCALE_H
#define SCALE_H

#include <stdbool.h>
#include <stdint.h>

#define SCALE_WINDOW 16 /* results, at 40 a second */

typedef struct {
    int32_t value; /* at the end of the line, in counts of the converter */
    int32_t mean;
    int32_t slope; /* counts a second */
    int32_t rough; /* the greatest distance of a result from the line */
} scale_line;

void scale_start(void);

typedef enum {
    SCALE_WAIT,        /* no new result */
    SCALE_FILLING,     /* there is one, but not yet a whole window of them */
    SCALE_LINE,        /* `out` is new */
    SCALE_WIRE_SUPPLY, /* red or black is off */
    SCALE_WIRE_GREEN,
    SCALE_WIRE_WHITE,
    SCALE_DEAD, /* the converter does not answer */
} scale_event;

/* Call it at least every 20 ms. */
scale_event scale_poll(scale_line *out);

#endif
