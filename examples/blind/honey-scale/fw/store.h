/* The calibration, kept without power. */
#ifndef STORE_H
#define STORE_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    int32_t zero; /* counts of the converter with an empty plate */
    int32_t span; /* what `grams` add to it; negative if green and white are the other way round */
    int32_t grams;
} calibration;

typedef enum { STORE_FOUND, STORE_EMPTY, STORE_DEAD } store_result;

store_result store_load(calibration *out);
/* Overwrites the older of two copies and reads it back, so that a power cut leaves the other. */
bool store_save(const calibration *c);

#endif
