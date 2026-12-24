/* Driver for the RV-3028-C7 on any hal.h. All return 0 or a negative HAL_E* code.
 *
 * Every day before midnight the clock reads its settings from its EEPROM again, so these functions keep
 * what lasts there and write it only when it differs: a byte bears 100 writes when hot, 10000 at 25 C. */
#ifndef RV3028_DRV_H
#define RV3028_DRV_H

#include "hal.h"

typedef struct rv3028_time {
    uint16_t year; /* 2000 to 2099 */
    uint8_t month, date, hour, minute, second;
    uint8_t weekday; /* 0 to 6; which one is 0 is up to you */
} rv3028_time;

/* When it lives on VBACKUP. */
enum {
    RV3028_NEVER = 0x00,
    RV3028_LOWER = 0x04, /* while VDD is lower than VBACKUP; not for 3.3 V and a cell of 3 V */
    RV3028_LEVEL = 0x0c, /* while VDD is lower than 2 V and VBACKUP is not */
};
/* Charges VBACKUP from VDD through this resistor. Only for what may be charged. */
enum {
    RV3028_CHARGE_3K = 0x20,
    RV3028_CHARGE_5K = 0x21,
    RV3028_CHARGE_9K = 0x22,
    RV3028_CHARGE_15K = 0x23,
};
/* The wave at CLKOUT. */
enum {
    RV3028_32768HZ = 0x80,
    RV3028_8192HZ = 0x81,
    RV3028_1024HZ = 0x82,
    RV3028_64HZ = 0x83,
    RV3028_32HZ = 0x84,
    RV3028_1HZ = 0x85,
    RV3028_NO_WAVE = 0x07,
};

/* Waits up to `patience_ms` until it answers and has read its EEPROM, 0.2 s after power, and up to 3 s in the cold. */
int rv3028_start(hal_i2c bus, uint8_t address, uint32_t patience_ms);
/* `backup` is one of the modes above, with a charger or without. Takes 40 ms if there is something to change. */
int rv3028_configure(hal_i2c bus, uint8_t address, uint8_t wave, uint8_t backup);

int rv3028_set(hal_i2c bus, uint8_t address, const rv3028_time *t);
/* HAL_EDATA if all supplies were gone since the clock was set; `t` holds what it says. */
int rv3028_get(hal_i2c bus, uint8_t address, rv3028_time *t);
/* A second counter of 32 bits beside the calendar, which knows nothing of it. */
int rv3028_set_unix(hal_i2c bus, uint8_t address, uint32_t seconds);
int rv3028_get_unix(hal_i2c bus, uint8_t address, uint32_t *seconds);

/* INT goes low each day at this time, until rv3028_quiet(). */
int rv3028_alarm(hal_i2c bus, uint8_t address, uint8_t hour, uint8_t minute);
/* INT goes low for 8 ms every 1 to 4095 s; 0 ends it. */
int rv3028_every(hal_i2c bus, uint8_t address, uint16_t seconds);
/* Notes when EVI goes high, or low, and pulls INT until rv3028_quiet(). */
int rv3028_watch(hal_i2c bus, uint8_t address, bool rising);
/* The first event since the last rv3028_quiet(), without its day of the week, and how many there were. */
int rv3028_event(hal_i2c bus, uint8_t address, rv3028_time *t, uint8_t *count);

enum { RV3028_EVENT = 0x02, RV3028_ALARM = 0x04, RV3028_TIMER = 0x08, RV3028_BACKED = 0x20 };
/* Lets go of INT and tells what has happened since the last time: some of the bits above. */
int rv3028_quiet(hal_i2c bus, uint8_t address, uint8_t *what);

#endif
