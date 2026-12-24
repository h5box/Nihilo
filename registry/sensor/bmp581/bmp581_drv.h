/* Driver for the Bosch Sensortec BMP581 on any hal.h. */
#ifndef BMP581_DRV_H
#define BMP581_DRV_H

#include "hal.h"

typedef struct {
    int32_t milli_celsius;
    uint32_t centi_pascals; /* the sensor counts in 1/64 Pa */
} bmp581_air;

/* One measurement with 16 samples of the pressure, for which the datasheet gives a noise of
 * 0.21 Pa. Takes 16 to 30 ms, nearly all of it asleep, and leaves the sensor asleep. Returns 0
 * or a negative HAL_E* code, HAL_EDATA if something else answers at this address or there is no
 * result; then `air` keeps what it had. */
int bmp581_read(hal_i2c bus, uint8_t address, bmp581_air *air);

#endif
