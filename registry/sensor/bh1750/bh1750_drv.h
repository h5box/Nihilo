/* Driver for the ROHM BH1750FVI on any hal.h. */
#ifndef BH1750_DRV_H
#define BH1750_DRV_H

#include "hal.h"

/* The light in thousandths of a lux, in steps of 0.83 lx, up to 121 000 lx; more reads as
 * that. Takes 0.2 s, and 0.1 s more above 54 000 lx, nearly all of it asleep. It leaves the
 * sensor off. Returns 0 or a negative HAL_E* code; then `milli_lux` keeps what it had. The
 * sensor has no register that says who it is. */
int bh1750_read(hal_i2c bus, uint8_t address, uint32_t *milli_lux);

#endif
