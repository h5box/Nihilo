/* Driver for the TI TMP112 and TMP102 on any hal.h. */
#ifndef TMP112_DRV_H
#define TMP112_DRV_H

#include "hal.h"

/* One measurement in thousandths of a degree Celsius. Takes 12 to 20 ms, the first time
 * 45 ms more, nearly all of it asleep, and leaves the sensor switched off. Returns 0 or a
 * negative HAL_E* code, HAL_EDATA if something else answers at this address or there is no
 * result; then `milli_celsius` keeps what it had. */
int tmp112_read(hal_i2c bus, uint8_t address, int32_t *milli_celsius);

#endif
