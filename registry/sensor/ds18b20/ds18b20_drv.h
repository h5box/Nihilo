/* Driver for DS18B20 with a supply of their own, on one pin of any hal.h with a resistor
 * of 4.7 kohm to that supply. */
#ifndef DS18B20_DRV_H
#define DS18B20_DRV_H

#include "hal.h"

/* All of these return 0 or a negative HAL_E* code: HAL_ENACK if nobody answers, HAL_EBUS if
 * the wire stays low, HAL_EDATA if a checksum was wrong three times, HAL_ETIMEOUT if a
 * conversion does not end; then what they should have filled in keeps what it had.
 *
 * An interrupt that takes more than some 5 us in the middle of a bit spoils it. The one
 * that counts milliseconds is kept out of the way; what others do the checksums notice, and
 * the transfer is done again. */

/* Finds up to `most` sensors in the order of their numbers. Returns how many there are,
 * which may be more, or an error. Each takes 40 ms. */
int ds18b20_find(hal_pin pin, uint8_t (*roms)[8], int most);

/* One measurement; 2345 is 23.45 C. Takes up to 0.8 s, most of it asleep. `rom` says whose,
 * NULL that there is only one. A sensor whose supply failed in between would say 85 C: that
 * is measured again. */
int ds18b20_read(hal_pin pin, const uint8_t *rom, int16_t *centi_celsius);

#endif
