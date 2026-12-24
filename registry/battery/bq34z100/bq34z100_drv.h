/* Driver for the TI BQ34Z100-R2 on any hal.h. */
#ifndef BQ34Z100_DRV_H
#define BQ34Z100_DRV_H

#include "hal.h"

#define BQ34Z100_ADDRESS 0x55

/* What the gauge has to know about the board and its battery. */
typedef struct {
    uint16_t capacity_mah; /* of the whole battery, at a small current */
    uint8_t cells;         /* in series */
    /* Voltage of the battery that makes 1 V at BAT: with 400 and 22 kohm 19182. For one cell
     * without a divider 5000, the one inside. */
    uint16_t divider_mv;
    uint32_t shunt_microohms; /* 100 or more */
} bq34z100_pack;

/* All return 0 or a negative HAL_E* code. */

/* Writes this into the flash of the gauge if anything else stands there, and starts it anew:
 * that takes 2 s, and wears the flash, which is good for 20000 times. The battery has to have
 * 2.8 V a cell and the gauge must not be sealed. HAL_EDATA if the flash does not hold it
 * afterwards, HAL_ERANGE for a pack that cannot be. The first results come a second later. */
int bq34z100_setup(hal_i2c bus, uint8_t address, const bq34z100_pack *pack);

typedef struct {
    uint8_t percent;
    uint16_t remaining_mah, full_mah;
    uint16_t millivolts;
    int16_t milliamps;     /* less than 0 while the battery is used */
    int16_t decidegrees;   /* 0.1 C */
    uint16_t minutes_left; /* at this current, 65535 if none flows */
} bq34z100_reading;

/* New every second. */
int bq34z100_read(hal_i2c bus, uint8_t address, bq34z100_reading *out);

#endif
