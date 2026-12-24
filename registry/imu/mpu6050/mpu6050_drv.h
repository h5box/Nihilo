/* Driver for the InvenSense MPU-6050 over I2C on any hal.h. */
#ifndef MPU6050_DRV_H
#define MPU6050_DRV_H

#include "hal.h"
#include "imu_sample.h"

/* Wakes it: 16 g and 2000 degrees/s, 200 samples a second behind 44 Hz, a pulse at INT for each.
 * Sleeps 240 ms, after which there are data. Returns 0 or a negative HAL_E* code, HAL_EDATA if somebody
 * else answers. */
int mpu6050_start(hal_i2c bus, uint8_t address);

/* The latest sample; `out` keeps what it had if that fails. */
int mpu6050_read(hal_i2c bus, uint8_t address, imu_sample *out);

/* Thousandths of a degree Celsius on the chip; `out` keeps what it had if that fails. */
int mpu6050_read_temperature(hal_i2c bus, uint8_t address, int32_t *out);

#endif
