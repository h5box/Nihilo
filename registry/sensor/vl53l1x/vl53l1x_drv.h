#ifndef VL53L1X_DRV_H
#define VL53L1X_DRV_H

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

#define VL53L1X_ADDR 0x29u
#define VL53L1X_SENSOR_ID 0xeaccu

typedef enum {
    VL53L1X_DIST_SHORT = 1, /* up to 1.3 m */
    VL53L1X_DIST_LONG = 2,  /* up to 4.0 m */
} vl53l1x_distance_mode;

/* Reads 16-bit sensor ID at 0x010F..0x0110 (0xEACC on VL53L1X). */
int vl53l1x_read_id(hal_i2c bus, uint16_t *sensor_id);

/* Waits for firmware boot (0x00E5), configures 2V8 I/O mode, distance mode, and interrupt polarity. */
int vl53l1x_init(hal_i2c bus, bool io_2v8, vl53l1x_distance_mode mode);

/* Starts autonomous ranging (SYSTEM__MODE_START = 0x40). */
int vl53l1x_start(hal_i2c bus);

/* Stops ranging (SYSTEM__MODE_START = 0x00). */
int vl53l1x_stop(hal_i2c bus);

/* Blocks until a measurement is ready, reads distance in mm and validity, and clears the interrupt. */
int vl53l1x_read_mm(hal_i2c bus, uint16_t *mm, bool *valid);

#endif
