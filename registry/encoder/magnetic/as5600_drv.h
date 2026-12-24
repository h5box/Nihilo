/* Driver for the ams AS5600 over I2C on any hal.h. */
#ifndef AS5600_DRV_H
#define AS5600_DRV_H

#include "hal.h"

/* What as5600_check tells about the magnet. */
enum { AS5600_GOOD, AS5600_WEAK, AS5600_STRONG, AS5600_NO_MAGNET };

/* It answers 10 ms after it has got its supply. */
#define AS5600_START_MS 10

/* The angle in 4096 steps for a turn, 0 to 4095, as the filters leave it. `out` keeps what it
 * had if that fails. Returns 0 or a negative HAL_E* code. */
int as5600_read(hal_i2c bus, uint8_t address, uint16_t *out);

/* One of the above, or a negative HAL_E* code. */
int as5600_check(hal_i2c bus, uint8_t address);

/* Makes the place where the shaft stands the one that reads 0, until the supply goes. Sleeps 1 ms. */
int as5600_zero(hal_i2c bus, uint8_t address);

#endif
