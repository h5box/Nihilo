/* Driver for the Vishay VEML7700 on any hal.h. */
#ifndef VEML7700_DRV_H
#define VEML7700_DRV_H

#include "hal.h"

/* The light in thousandths of a lux, up to 120 000 lx, by the formula that Vishay gives for
 * a white LED. It measures with little gain, and again with more when that saw little: this
 * takes 0.14 s in the light, 0.28 s below 50 lx and 1.4 s below 3 lx, nearly all of it
 * asleep. It leaves the sensor switched off. Returns 0 or a negative HAL_E* code; then
 * `milli_lux` keeps what it had. */
int veml7700_read(hal_i2c bus, uint8_t address, uint32_t *milli_lux);

#endif
