/* Portable I2C driver for NXP LM75B 11-bit temperature sensor and thermal watchdog (Rev. 6.1). */
#ifndef LM75B_DRV_H
#define LM75B_DRV_H

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

/* Configures LM75B operating mode: shutdown, interrupt_mode (false = comparator),
 * active_high_os (false = active low), and fault_queue (0=1, 1=2, 2=4, 3=6 faults). */
int lm75b_config(hal_i2c bus, uint8_t address, bool shutdown, bool interrupt_mode, bool active_high_os,
                 uint8_t fault_queue);

/* Programs overtemperature trip threshold Tos and hysteresis Thyst in half-degree steps (0.5 C/LSB). */
int lm75b_set_thresholds(hal_i2c bus, uint8_t address, int16_t tos_half_c, int16_t thyst_half_c);

/* Reads temperature in milli-degrees Celsius (0.125 C resolution -> 125 mC steps). */
int lm75b_read_millicelsius(hal_i2c bus, uint8_t address, int32_t *milli_c);

#endif
