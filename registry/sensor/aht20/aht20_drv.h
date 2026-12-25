/* Driver for the Aosong AHT20 on any hal.h. */
#ifndef AHT20_DRV_H
#define AHT20_DRV_H

#include "hal.h"

/* 2345 is 23.45 C; 4512 is 45.12 % relative humidity. */
typedef struct {
    int16_t centi_celsius;
    uint16_t centi_percent;
} aht20_sample;

/* One measurement; takes 86 ms, most of it asleep. Returns 0 or a negative HAL_E* code,
 * HAL_EDATA if the checksum is wrong or the sensor says that it is still busy or not
 * calibrated; then `out` keeps what it had. */
int aht20_read(hal_i2c bus, uint8_t address, aht20_sample *out);

#endif
