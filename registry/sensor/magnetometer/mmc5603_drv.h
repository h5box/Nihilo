/* Driver for the MEMSIC MMC5603NJ over I2C on any hal.h. */
#ifndef MMC5603_DRV_H
#define MMC5603_DRV_H

#include "field_sample.h"
#include "hal.h"

/* Starts it anew, which takes 25 ms. Returns 0 or a
 * negative HAL_E* code, HAL_EDATA if somebody else answers. */
int mmc5603_start(hal_i2c bus, uint8_t address);

/* Measures, which takes 8 ms. `out` keeps what it had if that fails. */
int mmc5603_read(hal_i2c bus, uint8_t address, field_sample *out);

#endif
