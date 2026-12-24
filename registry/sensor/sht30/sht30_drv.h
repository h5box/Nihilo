/* Driver for the Sensirion SHT30 on any hal.h. */
#ifndef SHT30_DRV_H
#define SHT30_DRV_H

#include "hal.h"

/* 2345 is 23.45 C; 4512 is 45.12 % relative humidity. */
typedef struct {
    int16_t centi_celsius;
    uint16_t centi_percent;
} sht30_sample;

/* One measurement of high repeatability; takes 17 ms, most of it asleep.
 * Returns 0 or a negative HAL_E* code, HAL_EDATA if a checksum is wrong; then
 * `out` keeps what it had. */
int sht30_read(hal_i2c bus, uint8_t address, sht30_sample *out);

#endif
