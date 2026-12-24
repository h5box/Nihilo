/* Driver for the Bosch Sensortec BMP388 on any hal.h. */
#ifndef BMP388_DRV_H
#define BMP388_DRV_H

#include "hal.h"

typedef struct {
    int32_t milli_celsius;
    uint32_t centi_pascals;
} bmp388_air;

/* One measurement with 8 samples of the pressure, for which the datasheet gives a noise of
 * 2.3 Pa. Takes 23 to 40 ms, nearly all of it asleep, and leaves the sensor asleep. It keeps
 * nothing between calls: the trimming is read from the sensor every time, 21 bytes. Returns 0 or
 * a negative HAL_E* code, HAL_EDATA if something else answers at this address or there is no
 * result; then `air` keeps what it had. */
int bmp388_read(hal_i2c bus, uint8_t address, bmp388_air *air);

#endif
