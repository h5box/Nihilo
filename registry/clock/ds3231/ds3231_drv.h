/* Driver for the DS3231 on any hal.h. All return 0 or a negative HAL_E* code. */
#ifndef DS3231_DRV_H
#define DS3231_DRV_H

#include "hal.h"

typedef struct ds3231_time {
    uint16_t year; /* 2000 to 2099 */
    uint8_t month, date, hour, minute, second;
    uint8_t weekday; /* 1 to 7; which one is 1 is up to you */
} ds3231_time;

int ds3231_set(hal_i2c bus, uint8_t address, const ds3231_time *t);
/* HAL_EDATA if the clock has stood still since it was set; `t` holds what it says. */
int ds3231_get(hal_i2c bus, uint8_t address, ds3231_time *t);
/* INT goes low each day at this time, until ds3231_quiet(). */
int ds3231_alarm(hal_i2c bus, uint8_t address, uint8_t hour, uint8_t minute, uint8_t second);
int ds3231_quiet(hal_i2c bus, uint8_t address);
/* In hundredths of a degree; at most 64 s old. */
int ds3231_centidegrees(hal_i2c bus, uint8_t address, int32_t *temperature);

#endif
