/* nh_acts.h - what a scenario does to bodies: holds joints, twists them, pushes links.
 *
 * What acts follows from the time alone. So nothing has to be kept, and a run that is continued from a
 * copy goes on alike. */
#ifndef NH_ACTS_H
#define NH_ACTS_H

#include "nh_bodies.h"

typedef enum { NH_HOLD, NH_LET_GO, NH_TWIST, NH_PUSH, NH_PINCH } nh_deed;

typedef struct nh_act {
    uint64_t from,
        until; /* ps since the beginning, as nh_time; UINT64_MAX: until something else is said about the same thing */
    nh_deed deed;
    int link;
    double torque;             /* NH_TWIST: N m, or N of a slide */
    double force[3], point[3]; /* NH_PUSH: N along the world, m in the frame of the link */
    nh_thing thing;            /* NH_PINCH */
} nh_act;

/* Tells the bodies what acts at a moment, before the step that begins there. The acts are sorted by `from`. */
void nh_acts_tell(const nh_act *acts, int count, uint64_t now, nh_bodies *b);

#endif
