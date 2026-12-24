/* Driver for the ST LIS2DW12 over I2C on any hal.h. */
#ifndef LIS2DW12_DRV_H
#define LIS2DW12_DRV_H

#include "hal.h"

/* Wakes it: 16 g, 100 samples a second behind 50 Hz, with little noise. Sleeps 52 ms, after which there
 * are data that may be used. Returns 0 or a negative HAL_E* code, HAL_EDATA if somebody else answers. */
int lis2dw12_start(hal_i2c bus, uint8_t address);

/* The latest sample along the axes drawn on the chip; `milli_g` keeps what it had if that fails. */
int lis2dw12_read(hal_i2c bus, uint8_t address, int16_t milli_g[3]);

#endif
