/* Driver for the WCH CH224A on any hal.h. The chip answers only while CFG1 has a resistor to ground. */
#ifndef CH224A_DRV_H
#define CH224A_DRV_H

#include "hal.h"

/* All return 0 or a negative HAL_E* code. */

/* Asks for 5, 9, 12, 15, 20 or 28 V instead of what the resistor says, HAL_EDATA for any other. PG goes
 * low when it is there; the change takes some 100 ms. The device has to bear the voltage. */
int ch224a_ask(hal_i2c bus, uint8_t address, int volts);

/* What the charger lets it take at the present voltage; 0 if it does not speak USB Power Delivery. */
int ch224a_milliamps(hal_i2c bus, uint8_t address, int32_t *milliamps);

#endif
