/* What all inertial sensors have in common: how the board is moved, and what a chip makes of
 * it. Accelerations are in g and rates in degrees a second, along the axes that the datasheet
 * draws on the chip. At rest an axis that points up tells +1 g. */
#ifndef MOTION_H
#define MOTION_H

#include "nh_model.h"
#include <math.h>

static const int ACCEL[3] = {STIM_ACCEL_X, STIM_ACCEL_Y, STIM_ACCEL_Z};
#ifdef STIM_GYRO_X
static const int GYRO[3] = {STIM_GYRO_X, STIM_GYRO_Y, STIM_GYRO_Z};
#endif

/* A deviate with the spread 1, by adding up twelve even ones. */
static inline double motion_noise(uint64_t *dice) {
    double sum = -6;
    if (!*dice)
        *dice = 0x9e3779b97f4a7c15u;
    for (int i = 0; i < 12; i++) {
        *dice ^= *dice << 13;
        *dice ^= *dice >> 7;
        *dice ^= *dice << 17;
        sum += (double)(*dice >> 40) / 16777216.0;
    }
    return sum;
}

/* `offset` is the most by which a good piece is wrong, `density` its noise in a bandwidth of
 * 1 Hz, both in the unit of the axis. */
static inline double motion_accel(nh_part *p, uint64_t *dice, int axis, double offset, double density, double hertz) {
    return nh_stimulus(p, ACCEL[axis]) + offset * nh_stimulus(p, STIM_ACCEL_BIAS) +
           nh_stimulus(p, STIM_NOISE) * density * sqrt(hertz) * motion_noise(dice);
}

#ifdef STIM_GYRO_X /* not every chip has a gyroscope */
static inline double motion_gyro(nh_part *p, uint64_t *dice, int axis, double offset, double density, double hertz) {
    return nh_stimulus(p, GYRO[axis]) + offset * nh_stimulus(p, STIM_GYRO_BIAS) +
           nh_stimulus(p, STIM_NOISE) * density * sqrt(hertz) * motion_noise(dice);
}
#endif

/* A register of 16 bits stops at its ends. */
static inline int16_t motion_word(double x) {
    return (int16_t)(x >= 32767 ? 32767 : x <= -32768 ? -32768 : lrint(x));
}

static inline nh_time motion_period(double hertz) {
    return (nh_time)(NH_S / hertz + 0.5);
}

static inline nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}

#endif
