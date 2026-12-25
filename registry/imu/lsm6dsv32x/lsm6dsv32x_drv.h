/* Portable I2C driver for ST LSM6DSV32X high-impact 32 g 6-axis IMU. */
#ifndef LSM6DSV32X_DRV_H
#define LSM6DSV32X_DRV_H

#include "hal.h"
#include "imu_sample.h"

#define LSM6DSV32X_ADDR_LO 0x6Au
#define LSM6DSV32X_ADDR_HI 0x6Bu
#define LSM6DSV32X_WHO_AM_I_VAL 0x70u

/* Verifies WHO_AM_I (0x70), soft-resets, configures +/-32 g accel and +/-2000 dps gyro at 240 Hz,
 * and waits for boot + 40 ms gyro turn-on. Returns HAL_OK or a negative HAL_E* code. */
int lsm6dsv32x_start(hal_i2c bus, uint8_t address);

/* Burst-reads gyro and accelerometer axes into `out` (mg and mdps). */
int lsm6dsv32x_read(hal_i2c bus, uint8_t address, imu_sample *out);

#endif
