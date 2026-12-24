/* Driver for the Sensirion SGP40 on any hal.h. */
#ifndef SGP40_DRV_H
#define SGP40_DRV_H

#include "hal.h"

/* What the datasheet calls no compensation: 25 C and 50 % of humidity. */
#define SGP40_CENTI_CELSIUS 2500
#define SGP40_CENTI_PERCENT 5000

/* Measures once; takes 34 ms, most of it asleep, and leaves the sensor hot, as it is meant
 * to be when this is called once in a second. `centi_celsius` and `centi_percent` are what
 * the air is like. The number in `ticks` falls by about 870 with each doubling of what is in
 * the air; what it is in clean air differs from sensor to sensor and from day to day, so
 * compare it with what it was before. The first after the start and after sgp40_off() is
 * to be thrown away. Returns 0 or a negative HAL_E* code, HAL_EDATA if a checksum is wrong;
 * then `ticks` keeps what it had. */
int sgp40_read(hal_i2c bus, uint8_t address, int16_t centi_celsius, uint16_t centi_percent, uint16_t *ticks);

/* Lets it cool down. It draws 34 uA then, and not 3 mA. */
int sgp40_off(hal_i2c bus, uint8_t address);

#endif
