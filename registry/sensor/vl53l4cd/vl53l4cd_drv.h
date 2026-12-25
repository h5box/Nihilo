#ifndef VL53L4CD_DRV_H
#define VL53L4CD_DRV_H

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

#define VL53L4CD_ADDR 0x29u
#define VL53L4CD_SENSOR_ID 0xebaau

/* Reads 16-bit sensor ID at 0x010F..0x0110 (0xEBAA on VL53L4CD). */
int vl53l4cd_read_id(hal_i2c bus, uint16_t *sensor_id);

/* Polls FIRMWARE__SYSTEM_STATUS (0x00E5) until boot completes, then configures interrupt polarity. */
int vl53l4cd_init(hal_i2c bus);

/* Starts continuous ranging (SYSTEM__START = 0x21). */
int vl53l4cd_start(hal_i2c bus);

/* Stops ranging (SYSTEM__START = 0x00). */
int vl53l4cd_stop(hal_i2c bus);

/* Blocks until a measurement is ready, reads distance in mm and validity, and clears the interrupt. */
int vl53l4cd_read_mm(hal_i2c bus, uint16_t *mm, bool *valid);

#endif
