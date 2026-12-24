/* Driver for the Bosch Sensortec BME688 on any hal.h. */
#ifndef BME688_DRV_H
#define BME688_DRV_H

#include "hal.h"

typedef struct {
    int32_t milli_celsius;
    uint32_t pascals;
    uint32_t milli_percent; /* relative humidity */
    /* Of the layer that feels gases: it falls when there is more to smell. 0 if the plate has not become as hot as it
     * should. What it means for the air, only a comparison with the hours before says; Bosch's own index of the
     * quality of the air is in a library that is not here. */
    uint32_t gas_ohms;
} bme688_air;

/* One measurement of all four, with the plate at 320 C for 100 ms. Takes 114 to 130 ms, nearly all of it asleep, and
 * leaves the sensor asleep. The plate draws up to 18 mA; asked more often than each 3 s it warms the other
 * three. It keeps nothing between calls: the trimming is read from the sensor every time. Returns 0 or a negative
 * HAL_E* code, HAL_EDATA if something else answers at this address or there is no result; then `air` keeps what
 * it had. */
int bme688_read(hal_i2c bus, uint8_t address, bme688_air *air);

#endif
