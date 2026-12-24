/* Driver for the Bosch BMI270 over I2C on any hal.h. */
#ifndef BMI270_DRV_H
#define BMI270_DRV_H

#include "hal.h"
#include "imu_sample.h"

#define BMI270_CONFIG_BYTES 8192

/* Brings it its configuration and turns it on: 16 g at 100 Hz, 2000 degrees/s at 200 Hz, a pulse at INT1 for each
 * sample. The chip measures nothing without `config`, the array `bmi270_config_file` out of bmi270.c in Bosch's
 * BMI270 Sensor API, which is not part of this package. It may stay in flash. Takes about 0.4 s at 400 kHz.
 * Returns 0 or a negative HAL_E* code, HAL_EDATA if somebody else answers or the chip does not start with it. */
int bmi270_start(hal_i2c bus, uint8_t address, const uint8_t config[BMI270_CONFIG_BYTES]);

/* The latest sample; `out` keeps what it had if that fails. The rate about x is what the chip tells: the
 * datasheet (4.6.2) takes off a share of z that differs from chip to chip, at most 1/8. */
int bmi270_read(hal_i2c bus, uint8_t address, imu_sample *out);

/* Thousandths of a degree Celsius on the chip; `out` keeps what it had if that fails. */
int bmi270_read_temperature(hal_i2c bus, uint8_t address, int32_t *out);

#endif
