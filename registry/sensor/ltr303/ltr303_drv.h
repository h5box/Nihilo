/* Driver for the Lite-On LTR-303ALS-01 and LTR-329ALS-01 on any hal.h. */
#ifndef LTR303_DRV_H
#define LTR303_DRV_H

#include "hal.h"

/* The light in thousandths of a lux, up to 64 000 lx; more reads as that. It measures with
 * gain 1, and again with gain 96 when that saw little: this takes 0.13 s in the light and
 * 0.26 s below 300 lx or so, nearly all of it asleep, and up to 0.1 s more just after the
 * supply came, 1 s with an LTR-329. It leaves the sensor in standby.
 * Returns 0 or a negative HAL_E* code, HAL_EDATA if something else answers at this address
 * or there is no result; then `milli_lux` keeps what it had. */
int ltr303_read(hal_i2c bus, uint8_t address, uint32_t *milli_lux);

#endif
