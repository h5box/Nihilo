/* What the sensors of a field have in common: registers on the I2C bus with the number of the first
 * one in the first byte, and a field that is a little wrong and a little noisy. */
#ifndef FIELD_H
#define FIELD_H

#include "nh_model.h"
#include <math.h>
#include <string.h>

static const int FIELD[3] = {STIM_FIELD_X, STIM_FIELD_Y, STIM_FIELD_Z};

typedef struct pointer {
    uint8_t reg;
    bool set;
} pointer;

/* A deviate with the spread 1, by adding up twelve even ones. */
static inline double field_noise(uint64_t *dice) {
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

/* `rest` is the most by which a good piece is wrong without a field, `noise` what it usually spreads. */
static inline double field_seen(nh_part *p, uint64_t *dice, int axis, double rest, double noise) {
    return nh_stimulus(p, FIELD[axis]) + rest * nh_stimulus(p, STIM_BIAS) +
           nh_stimulus(p, STIM_NOISE) * noise * field_noise(dice);
}

static inline int32_t field_word(double x, int32_t least, int32_t most) {
    return x <= least ? least : x >= most ? most : (int32_t)lrint(x);
}

#endif
