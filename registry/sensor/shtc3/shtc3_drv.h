/* Driver for the Sensirion SHTC3 on any hal.h. */
#ifndef SHTC3_DRV_H
#define SHTC3_DRV_H

#include "hal.h"

/* 2345 is 23.45 C; 4512 is 45.12 % relative humidity. */
typedef struct {
    int16_t centi_celsius;
    uint16_t centi_percent;
} shtc3_sample;

/* Wakes it, measures once and lets it sleep again; takes 16 ms, most of it asleep.
 * Returns 0 or a negative HAL_E* code, HAL_EDATA if a checksum is wrong; then
 * `out` keeps what it had. */
int shtc3_read(hal_i2c bus, uint8_t address, shtc3_sample *out);

#endif
