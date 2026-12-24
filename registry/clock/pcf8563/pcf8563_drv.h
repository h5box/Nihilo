/* Driver for the PCF8563 on any hal.h. All return 0 or a negative HAL_E* code. */
#ifndef PCF8563_DRV_H
#define PCF8563_DRV_H

#include "hal.h"

typedef struct pcf8563_time {
    uint16_t year; /* 2000 to 2099 */
    uint8_t month, date, hour, minute, second;
    uint8_t weekday; /* 0 to 6; which one is 0 is up to you */
} pcf8563_time;

/* Waits up to `patience_ms` for the crystal, before which nobody answers, and switches off the wave at
 * CLKOUT, which takes as much current as all the rest. */
int pcf8563_start(hal_i2c bus, uint8_t address, uint32_t patience_ms);
/* The first second is half a second long. */
int pcf8563_set(hal_i2c bus, uint8_t address, const pcf8563_time *t);
/* HAL_EDATA if the supply was gone since the clock was set; `t` holds what it says. */
int pcf8563_get(hal_i2c bus, uint8_t address, pcf8563_time *t);
/* INT goes low each day at this time, until pcf8563_quiet(). */
int pcf8563_alarm(hal_i2c bus, uint8_t address, uint8_t hour, uint8_t minute);
/* INT goes low every 1 to 255 s, until pcf8563_quiet(); 0 ends it. */
int pcf8563_every(hal_i2c bus, uint8_t address, uint8_t seconds);
/* Lets go of INT and tells who had pulled it: 1 the alarm, 2 the timer, 3 both. */
int pcf8563_quiet(hal_i2c bus, uint8_t address, uint8_t *who);

#endif
