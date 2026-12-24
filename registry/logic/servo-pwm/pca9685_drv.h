/* Driver for the PCA9685 on any hal.h. All return 0 or a negative HAL_E* code.
 *
 * The chip goes on by itself while the controller starts anew: what must not move without a controller
 * needs its OE at a pin of the controller, with a pull-up resistor. */
#ifndef PCA9685_DRV_H
#define PCA9685_DRV_H

#include "hal.h"

/* All outputs off, then the frequency, 24 to 1526 Hz; takes a millisecond. */
int pca9685_start(hal_i2c bus, uint8_t address, uint32_t hertz);
/* The frequency that comes of it, in thousandths, if the oscillator has exactly 25 MHz. */
uint32_t pca9685_millihertz(uint32_t hertz);
/* High for `us` microseconds of each period from the next one on; 0: never. For servos. */
int pca9685_pulse(hal_i2c bus, uint8_t address, uint32_t hertz, int output, uint32_t us);
/* High for `counts` of 4096; from 4096 on: always. */
int pca9685_duty(hal_i2c bus, uint8_t address, int output, uint32_t counts);

#endif
