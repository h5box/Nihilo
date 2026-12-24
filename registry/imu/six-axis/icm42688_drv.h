/* Driver for the TDK InvenSense ICM-42688-P over I2C on any hal.h. */
#ifndef ICM42688_DRV_H
#define ICM42688_DRV_H

#include "hal.h"
#include "imu_sample.h"

/* Wakes it: 16 g and 2000 degrees/s, 1000 samples a second behind 250 Hz. Sleeps 45 ms, after which
 * there are data. Returns 0 or a negative HAL_E* code, HAL_EDATA if somebody else answers. */
int icm42688_start(hal_i2c bus, uint8_t address);

/* The latest sample; `out` keeps what it had if that fails. */
int icm42688_read(hal_i2c bus, uint8_t address, imu_sample *out);

#endif
