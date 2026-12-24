/* The noise of a converter: a deviate with the spread 1, by adding up twelve even ones. */
#ifndef NOISE_H
#define NOISE_H

#include <stdint.h>

static inline double noise(uint64_t *dice) {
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

#endif
