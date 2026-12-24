/* Driver for the Maxim MAX17048 fuel gauge, on any hal.h. */
#ifndef MAX17048_DRV_H
#define MAX17048_DRV_H

#include "hal.h"

#define MAX17048_ADDRESS 0x36

typedef struct {
    uint8_t low_percent;        /* 1 to 32: ALRT falls when the charge goes below it */
    uint16_t least_mv, most_mv; /* ALRT falls outside of them, in steps of 20 mV up to 5100; 0 and 5100 for never */
} max17048_limits;

/* All return 0 or a negative HAL_E* code. */

/* Forgets with its supply: call it when the processor starts and when max17048_read() says `fresh`.
 * HAL_ERANGE for limits it cannot keep, HAL_EDATA if another chip answers. */
int max17048_setup(hal_i2c bus, uint8_t address, const max17048_limits *limits);

typedef struct {
    uint16_t millivolts;
    uint16_t percent_256; /* charge in 1/256 percent */
    int32_t rate;         /* 0.001 percent an hour, less than 0 while the cell empties */
    bool fresh;           /* it has lost its supply since max17048_setup() */
} max17048_reading;

/* The first charge is there 0.2 s after the cell, a new voltage every 0.25 s, or every 45 s while little flows. */
int max17048_read(hal_i2c bus, uint8_t address, max17048_reading *out);

enum { MAX17048_LOW = 1, MAX17048_UNDER = 2, MAX17048_OVER = 4 };

/* What made ALRT fall, as a sum of the above, and lets go of it. A voltage that stays outside pulls it again. */
int max17048_alert(hal_i2c bus, uint8_t address, unsigned *why);

#endif
