/* Driver for the TI INA219 on any hal.h. */
#ifndef INA219_DRV_H
#define INA219_DRV_H

#include "hal.h"

/* The largest voltage across the shunt: the smallest range that fits is the most exact. */
typedef enum { INA219_40MV, INA219_80MV, INA219_160MV, INA219_320MV } ina219_range;

/* All return 0 or a negative HAL_E* code. */

/* Resets the chip and has it measure shunt and bus in turn from now on, each result the
 * mean of 2 to the power of `samples` conversions of 532 us, 0 to 7. */
int ina219_start(hal_i2c bus, uint8_t address, ina219_range range, uint8_t samples);

/* The latest result. The current is `shunt_microvolts` over the ohms of the shunt:
 * microvolts over milliohms are milliamperes. */
int ina219_read(hal_i2c bus, uint8_t address, int32_t *bus_millivolts, int32_t *shunt_microvolts);

#endif
