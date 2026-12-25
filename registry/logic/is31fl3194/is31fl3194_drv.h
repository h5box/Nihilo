/* Portable I2C driver for Lumissil IS31FL3194 3-channel RGB LED driver (Rev C). */
#ifndef IS31FL3194_DRV_H
#define IS31FL3194_DRV_H

#include "hal.h"

#define IS31FL3194_ADDRESS 0x53u
#define IS31FL3194_PRODUCT_ID 0xCEu

/* Current band selections for register 0x03 (Table 4 p. 9). */
#define IS31FL3194_BAND_10MA 0u
#define IS31FL3194_BAND_20MA 1u
#define IS31FL3194_BAND_30MA 2u
#define IS31FL3194_BAND_40MA 3u

/* Verifies Product ID (0xCE), resets registers, enables normal Current Level mode and OUT1..OUT3. */
int is31fl3194_init(hal_i2c bus, uint8_t address);

/* Configures per-channel full-scale current band (IS31FL3194_BAND_10MA..40MA) in register 0x03. */
int is31fl3194_set_band(hal_i2c bus, uint8_t address, uint8_t band1, uint8_t band2, uint8_t band3);

/* Writes non-contiguous Current Level registers (0x10, 0x21, 0x32) and latches with 0x40 = 0xC5. */
int is31fl3194_set_rgb(hal_i2c bus, uint8_t address, uint8_t out1, uint8_t out2, uint8_t out3);

#endif
