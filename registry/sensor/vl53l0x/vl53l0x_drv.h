#ifndef VL53L0X_DRV_H
#define VL53L0X_DRV_H

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

#define VL53L0X_ADDR 0x29u
#define VL53L0X_MODEL_ID 0xeeu

/* Reads reference identification registers 0xC0 (0xEE) and 0xC1 (0xAA). */
int vl53l0x_read_id(hal_i2c bus, uint8_t *model_id, uint8_t *module_type);

/* Configures 2V8 I/O mode and GPIO1 new-sample-ready interrupt polarity. */
int vl53l0x_init(hal_i2c bus, bool io_2v8);

/* Starts a single-shot ranging measurement and blocks until ready, returning distance in mm.
 * Sets *valid to true when range status indicates a valid target (30..2000 mm). */
int vl53l0x_measure_mm(hal_i2c bus, uint16_t *mm, bool *valid);

#endif
