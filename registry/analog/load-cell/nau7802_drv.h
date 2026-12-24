/* Driver for the Nuvoton NAU7802 over I2C on any hal.h: a bridge at its first input, supplied by
 * the regulator of the chip, with a gain of 128. */
#ifndef NAU7802_DRV_H
#define NAU7802_DRV_H

#include "hal.h"

/* What the regulator gives; the supply has to be 0.3 V higher. */
typedef enum {
    NAU7802_4V5,
    NAU7802_4V2,
    NAU7802_3V9,
    NAU7802_3V6,
    NAU7802_3V3,
    NAU7802_3V0,
    NAU7802_2V7,
    NAU7802_2V4,
} nau7802_volts;

/* Results a second. */
typedef enum { NAU7802_10_SPS = 0, NAU7802_80_SPS = 3 } nau7802_rate;

/* Resets it, starts it and has it take its own offset away, which lasts several results. Six more
 * later there is the first one. Returns 0 or a negative HAL_E* code; HAL_ETIMEOUT if the chip does
 * not start or does not end. */
int nau7802_start(hal_i2c bus, uint8_t address, nau7802_volts volts, nau7802_rate rate);

/* The result that nobody has read, +-8388608 for half of the reference divided by 128. Returns 1 if
 * there is one, 0 if not, and `out` keeps what it had, or a negative HAL_E* code. */
int nau7802_read(hal_i2c bus, uint8_t address, int32_t *out);

#endif
