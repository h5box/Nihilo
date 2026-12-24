/* Driver for the Bosch Sensortec BME280 on any hal.h. */
#ifndef BME280_DRV_H
#define BME280_DRV_H

#include "hal.h"

typedef struct {
    int32_t milli_celsius;
    uint32_t pascals;
    uint32_t milli_percent; /* relative humidity */
} bme280_air;

/* One measurement of all three. Takes 14 to 20 ms, nearly all of it asleep, and leaves the
 * sensor asleep. It keeps nothing between calls: the trimming is read from the sensor every
 * time, 33 bytes. Returns 0 or a negative HAL_E* code, HAL_EDATA if something else answers at
 * this address or there is no result; then `air` keeps what it had. */
int bme280_read(hal_i2c bus, uint8_t address, bme280_air *air);

#endif
