/* slowclock.h - sleep that takes 10 uA instead of milliamperes.
 *
 * hal.h knows no sleep deeper than hal_idle(), which wakes a thousand times a second. This is the
 * standby mode of the CH32V003 with its auto-wakeup, both written after chapters 2 and 6 of the
 * reference manual, V1.9 (https://www.wch-ic.com/download/file?id=358). Pins keep their levels in
 * it, the watchdog goes on, and hal_millis() stands still. */
#ifndef SLOWCLOCK_H
#define SLOWCLOCK_H

#include <stdint.h>

/* How long one slowclock_doze() lasts. The slow oscillator is anywhere between 100 and 150 kHz. */
typedef enum {
    SLOWCLOCK_SECOND,  /* 0.96 s, 0.82 to 1.23 s */
    SLOWCLOCK_QUARTER, /* 0.256 s, 0.218 to 0.328 s */
} slowclock_tick;

/* Once, before anything else of this file. */
void slowclock_start(void);

void slowclock_set(slowclock_tick tick);

/* Sleeps for one tick. */
void slowclock_doze(void);

/* Microseconds that one quarter takes, as exact as the fast oscillator, for which it stays awake
 * for one to two of them. */
uint32_t slowclock_measure_quarter(void);

/* The converter that hal_supply_mv() has used would go on taking current in standby. */
void slowclock_converter_off(void);

#endif
