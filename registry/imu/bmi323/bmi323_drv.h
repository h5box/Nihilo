/* Portable I2C driver for Bosch Sensortec BMI323 (16-bit registers, 2 I2C dummy bytes on read). */
#ifndef BMI323_DRV_H
#define BMI323_DRV_H

#include "hal.h"
#include "imu_sample.h"

#define BMI323_ADDR_LO 0x68u
#define BMI323_ADDR_HI 0x69u
#define BMI323_CHIP_ID_LOW 0x43u

/* Soft-resets BMI323, verifies CHIP_ID low byte (0x43), and configures +/-16 g accel and
 * +/-2000 dps gyro at 200 Hz in High-Performance mode. Waits for 30 ms gyro startup. */
int bmi323_start(hal_i2c bus, uint8_t address);

/* Burst-reads 6 axes (skipping the 2 mandatory I2C dummy bytes) into `out` (mg and mdps). */
int bmi323_read(hal_i2c bus, uint8_t address, imu_sample *out);

#endif
