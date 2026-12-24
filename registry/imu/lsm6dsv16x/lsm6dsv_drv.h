/* Driver for the ST LSM6DSV16X over I2C on any hal.h. */
#ifndef LSM6DSV_DRV_H
#define LSM6DSV_DRV_H

#include "hal.h"
#include "imu_sample.h"

/* Wakes it: 16 g and 2000 degrees/s, 240 samples a second of both. Sleeps 57 ms, after which there are
 * data. Returns 0 or a negative HAL_E* code, HAL_EDATA if somebody else answers. */
int lsm6dsv_start(hal_i2c bus, uint8_t address);

/* The latest sample; `out` keeps what it had if that fails. */
int lsm6dsv_read(hal_i2c bus, uint8_t address, imu_sample *out);

#endif
