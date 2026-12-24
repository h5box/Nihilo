/* Driver for the ST LIS2MDL over I2C on any hal.h. */
#ifndef LIS2MDL_DRV_H
#define LIS2MDL_DRV_H

#include "field_sample.h"
#include "hal.h"

/* Wakes it: 100 samples a second, its own error taken away. Sleeps 25 ms. Returns 0 or a
 * negative HAL_E* code, HAL_EDATA if somebody else answers. */
int lis2mdl_start(hal_i2c bus, uint8_t address);

/* The latest sample. `out` keeps what it had if that fails. */
int lis2mdl_read(hal_i2c bus, uint8_t address, field_sample *out);

#endif
