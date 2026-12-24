/* Driver for the Sensirion SCD40 on any hal.h. */
#ifndef SCD40_DRV_H
#define SCD40_DRV_H

#include "hal.h"

/* 2345 is 23.45 C; 4512 is 45.12 % relative humidity. */
typedef struct {
    uint16_t ppm; /* carbon dioxide */
    int16_t centi_celsius;
    uint16_t centi_percent;
} scd40_sample;

/* Lets it measure once in 5 s from now on; takes 0.53 s, because it stops first what
 * it may have been told before the processor was reset. Returns 0 or a negative HAL_E* code. */
int scd40_start(hal_i2c bus, uint8_t address);

/* The newest values. Returns 0, SCD40_WAIT if there have been none since the last call, or a
 * negative HAL_E* code, HAL_EDATA if a checksum is wrong; `out` changes only with 0. A sensor
 * that lost its supply has to be started again: when there is nothing for more than 6 s. */
enum { SCD40_WAIT = 1 };
int scd40_read(hal_i2c bus, uint8_t address, scd40_sample *out);

#endif
