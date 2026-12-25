/* Portable I2C driver for Texas Instruments HDC1080 humidity & temperature sensor (SNAS672A). */
#ifndef HDC1080_DRV_H
#define HDC1080_DRV_H

#include "hal.h"

#include <stdint.h>

#define HDC1080_MFR_ID_VAL 0x5449u
#define HDC1080_DEV_ID_VAL 0x1050u

/* Verifies Manufacturer ID (0x5449) and Device ID (0x1050) and configures 14-bit sequential
 * temperature + humidity acquisition (MODE=1). Call after the 15 ms startup period. */
int hdc1080_init(hal_i2c bus, uint8_t address);

/* Triggers a sequential 14-bit T+RH conversion, sleeps 15 ms for completion, and returns
 * temperature in centi-degrees Celsius (0.01 C) and humidity in centi-percent (0.01 %RH). */
int hdc1080_read(hal_i2c bus, uint8_t address, int16_t *temp_centi_c, uint16_t *rh_centi_pct);

#endif
