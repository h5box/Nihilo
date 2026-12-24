/* Driver for the TI BQ27220 with its shunt of 10 mohm, on any hal.h. */
#ifndef BQ27220_DRV_H
#define BQ27220_DRV_H

#include "hal.h"

#define BQ27220_ADDRESS 0x55

typedef struct {
    uint16_t capacity_mah;
    uint16_t charge_mv; /* what the charger ends at, 4200 for most cells */
    uint16_t taper_ma;  /* below this the cell is full; a little more than where the charger ends */
} bq27220_cell;

/* All return 0 or a negative HAL_E* code. */

/* Tells the gauge about its cell if it does not know it yet, and starts it anew: that takes up to 3 s.
 * It forgets it with its supply, so call it whenever the processor starts. HAL_EDATA if there is another
 * chip, if it does not enter the update, or does not hold what was written. The first results come 2 s
 * later. */
int bq27220_setup(hal_i2c bus, uint8_t address, const bq27220_cell *cell);

typedef struct {
    uint8_t percent;
    uint16_t remaining_mah, full_mah;
    uint16_t millivolts;
    int16_t milliamps;     /* less than 0 while the battery is used */
    int16_t decidegrees;   /* 0.1 C */
    uint16_t minutes_left; /* at this current, 65535 if none flows */
    bool full, low;        /* the charge has ended; less than 6 % are left */
} bq27220_reading;

/* New every second. The gauge must not be asked more than twice a second. */
int bq27220_read(hal_i2c bus, uint8_t address, bq27220_reading *out);

#endif
