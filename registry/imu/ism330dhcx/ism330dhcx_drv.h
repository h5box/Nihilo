/* Portable I2C driver for ST ISM330DHCX 6-axis industrial IMU. */
#ifndef ISM330DHCX_DRV_H
#define ISM330DHCX_DRV_H

#include "hal.h"
#include "imu_sample.h"

#define ISM330DHCX_ADDR_LO 0x6Au
#define ISM330DHCX_ADDR_HI 0x6Bu
#define ISM330DHCX_WHO_AM_I_VAL 0x6Bu

/* Verifies WHO_AM_I (0x6B), soft-resets, enables BDU + auto-increment, and configures
 * +/-16 g accelerometer and +/-2000 dps gyroscope at 208 Hz. Sleeps for boot + gyro turn-on. */
int ism330dhcx_start(hal_i2c bus, uint8_t address);

/* Burst-reads gyro and accelerometer axes into `out` (mg and mdps). */
int ism330dhcx_read(hal_i2c bus, uint8_t address, imu_sample *out);

#endif
