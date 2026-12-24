/* A chip whose accelerometer and gyroscope share one set of registers. */
#ifndef SIX_H
#define SIX_H

#include "motion.h"

/* Three axes of one kind. A rate of 0: they are off. */
typedef struct axes {
    double hertz, band; /* data rate and bandwidth of the noise */
    double per_unit;    /* counts for 1 g or 1 degree a second */
    double offset;      /* what the datasheet allows at rest */
    double density[3];  /* noise in a bandwidth of 1 Hz */
    int16_t data[3];
    bool valid, gyro;
    nh_time next;
} axes;

/* The first sample is there once the sensor has started and a period has gone by. */
static inline void axes_start(nh_part *p, axes *a, nh_time settle) {
    a->next = a->hertz > 0 ? nh_now(p) + settle + motion_period(a->hertz) : NH_NEVER;
}

/* Takes a sample if it is time for one. */
static inline bool axes_due(nh_part *p, axes *a, uint64_t *dice) {
    if (a->next > nh_now(p))
        return false;
    for (int i = 0; i < 3; i++) {
        double x = (a->gyro ? motion_gyro : motion_accel)(p, dice, i, a->offset, a->density[i], a->band);
        a->data[i] = motion_word(x * a->per_unit);
    }
    a->valid = true;
    a->next += motion_period(a->hertz);
    return true;
}

static inline void drive_interrupt(nh_part *p, int pin, bool active, bool active_high, bool push_pull) {
    bool high = active == active_high;
    nh_drive(p, pin, !high ? NH_LOW : push_pull ? NH_HIGH : NH_Z);
}

#endif
