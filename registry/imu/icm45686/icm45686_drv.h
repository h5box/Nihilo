/* Driver for the TDK InvenSense ICM-45686 over I2C on any hal.h. */
#ifndef ICM45686_DRV_H
#define ICM45686_DRV_H

#include "hal.h"
#include "imu_sample.h"

/* Wakes it: 16 g and 2000 degrees/s, 800 samples a second behind 200 Hz, and a pulse of 8 us upwards at INT1
 * for each of them. Sleeps 41 ms, after which there are data. Returns 0 or a negative HAL_E* code, HAL_EDATA
 * if somebody else answers. */
int icm45686_start(hal_i2c bus, uint8_t address);

int icm45686_read(hal_i2c bus, uint8_t address, imu_sample *out);

#endif
