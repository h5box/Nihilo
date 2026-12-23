/* Driver for the Sensirion SHT40 on any hal.h. */
#ifndef SHT40_DRV_H
#define SHT40_DRV_H

#include "hal.h"

/* 2345 is 23.45 C; 4512 is 45.12 % relative humidity. */
typedef struct {
    int16_t centi_celsius;
    uint16_t centi_percent;
} sht40_sample;

/* One high-precision measurement; takes about 10 ms, most of it asleep.
 * Returns 0 or a negative HAL_E* code, HAL_EDATA if a checksum is wrong; then
 * `out` keeps what it had. */
int sht40_read(hal_i2c bus, uint8_t address, sht40_sample *out);

#endif
