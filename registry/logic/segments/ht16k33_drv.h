/* Driver for the HT16K33A with 20 pins on any hal.h. */
#ifndef HT16K33_DRV_H
#define HT16K33_DRV_H

#include "hal.h"

/* All of these return 0 or a negative HAL_E* code. */

/* Wakes the chip, clears the display and switches it on at the least brightness. With `calls` ROW7 goes low
 * for a key instead of driving LEDs. Not before 1 ms after the supply has come. */
int ht16k33_start(hal_i2c bus, uint8_t address, bool calls);
/* `n` digits from COM0 + `first` on, ROW0 in bit 0. */
int ht16k33_show(hal_i2c bus, uint8_t address, int first, const uint8_t *segments, int n);
/* 0 to 15 for 1/16 to 16/16 of the time. */
int ht16k33_brightness(hal_i2c bus, uint8_t address, int level);
/* Keys that went down since the last call: bits 0 to 7 between COM1 and ROW0 to ROW7, 8 to 15 COM2, 16 to
 * 23 COM3. */
int ht16k33_keys(hal_i2c bus, uint8_t address, uint32_t *keys);
/* Dark, 1 uA, until ht16k33_start; a key wakes it as well. */
int ht16k33_sleep(hal_i2c bus, uint8_t address);

#endif
