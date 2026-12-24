/* Driver for the Lite-On LTR-303ALS-01 on any hal.h. */
#ifndef LTR303_DRV_H
#define LTR303_DRV_H

#include "hal.h"

/* The light in thousandths of a lux, up to 64 000 lx; more reads as that. It measures with
 * gain 1, and again with gain 96 when that saw little: this takes 0.24 s in the light and
 * 0.38 s below 300 lx or so, nearly all of it asleep. It leaves the sensor in standby.
 * Returns 0 or a negative HAL_E* code, HAL_EDATA if something else answers at this address
 * or there is no result; then `milli_lux` keeps what it had. */
int ltr303_read(hal_i2c bus, uint8_t address, uint32_t *milli_lux);

#endif
