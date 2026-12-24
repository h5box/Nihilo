/* Driver for the TI TCA9548A on any hal.h: parts with one address on one bus. */
#ifndef TCA9548A_DRV_H
#define TCA9548A_DRV_H

#include "hal.h"

/* Joins the bus with the channels whose bits are 1, and with no other. They stay until the next
 * call, also when the controller starts anew. Returns 0 or a negative HAL_E* code. */
int tca9548a_choose(hal_i2c bus, uint8_t address, uint8_t channels);

#endif
