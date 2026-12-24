/* Driver for the TDK InvenSense ICM-20948 and the magnetometer inside it, over I2C on any hal.h. */
#ifndef ICM20948_DRV_H
#define ICM20948_DRV_H

#include "field_sample.h"
#include "hal.h"
#include "imu_sample.h"

/* Wakes it: 16 g and 2000 degrees/s, 225 samples a second behind 51 Hz, a pulse at INT1 for each, and the
 * magnetometer 100 times a second. Sleeps 250 ms, after which there are data. Returns 0 or a negative HAL_E* code,
 * HAL_EDATA if somebody else answers. The magnetometer sits on the same bus at 0x0c from then on: only one of these
 * chips fits on a bus. */
int icm20948_start(hal_i2c bus, uint8_t address);

/* The latest sample; `out` keeps what it had if that fails. */
int icm20948_read(hal_i2c bus, uint8_t address, imu_sample *out);

/* The field along the axes of the accelerometer, though the magnetometer has its y and z the other way round.
 * HAL_EDATA if it is stronger than the 4.9 mT that can be told; `out` keeps what it had then. */
int icm20948_read_field(hal_i2c bus, field_sample *out);

/* Thousandths of a degree Celsius on the chip; `out` keeps what it had if that fails. */
int icm20948_read_temperature(hal_i2c bus, uint8_t address, int32_t *out);

#endif
