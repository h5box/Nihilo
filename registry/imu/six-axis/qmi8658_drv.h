/* Driver for the QST QMI8658A over I2C on any hal.h. */
#ifndef QMI8658_DRV_H
#define QMI8658_DRV_H

#include "hal.h"
#include "imu_sample.h"

/* Wakes it: 16 g and 2048 degrees/s, 224 samples a second behind 62 Hz. Sleeps 190 ms, after which
 * there are data. Returns 0 or a negative HAL_E* code, HAL_EDATA if somebody else answers. */
int qmi8658_start(hal_i2c bus, uint8_t address);

/* The latest sample; `out` keeps what it had if that fails. */
int qmi8658_read(hal_i2c bus, uint8_t address, imu_sample *out);

#endif
