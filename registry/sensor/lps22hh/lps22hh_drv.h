/* Portable I2C driver for STMicroelectronics LPS22HH barometer & temperature sensor (DocID030890 Rev 2). */
#ifndef LPS22HH_DRV_H
#define LPS22HH_DRV_H

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

#define LPS22HH_WHO_AM_I_VAL 0xB3u

/* Verifies WHO_AM_I (0xB3), enables BDU + auto-increment, configures ODR (0 = one-shot,
 * 1=1 Hz, 2=10 Hz, 3=25 Hz, 4=50 Hz, 5=75 Hz, 6=100 Hz, 7=200 Hz), and optionally routes
 * data-ready to INT_DRDY. Returns HAL_OK or a negative HAL_E* code. */
int lps22hh_init(hal_i2c bus, uint8_t address, uint8_t odr_code, bool drdy_int);

/* Starts a one-shot conversion (valid when initialized with odr_code = 0). */
int lps22hh_trigger_oneshot(hal_i2c bus, uint8_t address);

/* Checks whether a new pressure sample is ready (STATUS.P_DA). */
int lps22hh_data_ready(hal_i2c bus, uint8_t address, bool *ready);

/* Reads pressure in Pascals (hPa * 100) and temperature in centi-degrees Celsius (0.01 C). */
int lps22hh_read(hal_i2c bus, uint8_t address, int32_t *pressure_pa, int16_t *temp_centi_c);

#endif
