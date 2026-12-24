/* Driver for the Hynetek HUSB238 on any hal.h. */
#ifndef HUSB238_DRV_H
#define HUSB238_DRV_H

#include "hal.h"

/* All return 0 or a negative HAL_E* code. `volts` is 5, 9, 12, 15, 18 or 20. */

/* What has been agreed: the volts, and the current that may be taken. Both are 0 as long as the charger
 * has not said that it speaks USB Power Delivery. */
int husb238_contract(hal_i2c bus, uint8_t address, int *volts, int32_t *milliamps);

/* What the charger could give at `volts`; 0 if it does not have that. */
int husb238_offer(hal_i2c bus, uint8_t address, int volts, int32_t *milliamps);

/* Asks for one of the offers, whatever the resistors say; HAL_EDATA if the charger has no such. The
 * change takes some 100 ms; husb238_contract() tells when it is done. The device has to bear the voltage. */
int husb238_ask(hal_i2c bus, uint8_t address, int volts);

#endif
