/* What the versions of TI's DRV5032 have in common, datasheet of February 2022. */
#ifndef DRV5032_H
#define DRV5032_H

#include "nh_model.h"
#include <math.h>

#define STARTS (55 * NH_US)
#define PERIOD (50 * NH_MS)

typedef struct hall {
    bool near;
} hall;

/* The least, the usual and the most mT at which it operates and at which it lets go. */
typedef struct thresholds {
    double operates[3], releases[3];
} thresholds;

/* What of the range the stimulus from -1 to 1 asks for. */
static inline double within(const double range[3], double at) {
    return at < 0 ? range[1] + at * (range[1] - range[0]) : range[1] + at * (range[2] - range[1]);
}

/* One look at a field in mT, of either pole. */
static inline void look(hall *h, const thresholds *t, double at, double field) {
    h->near = fabs(field) > within(t->operates, at) || (h->near && fabs(field) >= within(t->releases, at));
}

#endif
