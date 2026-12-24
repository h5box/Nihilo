/* Driver for the TI TMP117 on any hal.h. */
#ifndef TMP117_DRV_H
#define TMP117_DRV_H

#include "hal.h"

/* One measurement, the mean of eight conversions, in thousandths of a degree Celsius.
 * Takes 145 to 160 ms, nearly all of it asleep, and leaves the sensor switched off. Returns 0
 * or a negative HAL_E* code, HAL_EDATA if something else answers at this address or
 * there is no result; then `milli_celsius` keeps what it had. */
int tmp117_read(hal_i2c bus, uint8_t address, int32_t *milli_celsius);

#endif
