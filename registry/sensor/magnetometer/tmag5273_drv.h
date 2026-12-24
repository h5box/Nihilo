/* Driver for the TI TMAG5273A1 over I2C on any hal.h. */
#ifndef TMAG5273_DRV_H
#define TMAG5273_DRV_H

#include "field_sample.h"
#include "hal.h"

/* Lets it measure 400 times a second up to 80 mT. Sleeps 4 ms. Returns 0 or a
 * negative HAL_E* code, HAL_EDATA if somebody else answers. */
int tmag5273_start(hal_i2c bus, uint8_t address);

/* The latest sample. `out` keeps what it had if that fails. */
int tmag5273_read(hal_i2c bus, uint8_t address, field_sample *out);

#endif
