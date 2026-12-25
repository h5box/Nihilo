/* Portable I2C driver for TE Connectivity MS5837-30BA (0..30 bar waterproof pressure sensor). */
#ifndef MS5837_DRV_H
#define MS5837_DRV_H

#include "hal.h"

#define MS5837_ADDR 0x76u

typedef enum {
    MS5837_OSR_256 = 0,
    MS5837_OSR_512 = 1,
    MS5837_OSR_1024 = 2,
    MS5837_OSR_2048 = 3,
    MS5837_OSR_4096 = 4,
    MS5837_OSR_8192 = 5,
} ms5837_osr;

typedef struct {
    uint16_t c[7]; /* PROM words 0..6 (word 0 holds CRC4 & version; words 1..6 hold C1..C6) */
} ms5837_cal;

/* Resets the sensor (0x1E), reads the 7-word factory PROM (0xA0..0xAC), and verifies CRC-4.
 * Returns HAL_OK or a negative HAL_E* code (HAL_EDATA on CRC mismatch). */
int ms5837_init(hal_i2c bus, ms5837_cal *cal);

/* Converts D1 and D2 at the chosen OSR, applies TE's 1st- and 2nd-order temperature compensation
 * (Figs. 9-10 pp. 11-12), and outputs pressure in pascals and temperature in hundredths of deg C. */
int ms5837_read(hal_i2c bus, const ms5837_cal *cal, ms5837_osr osr, int32_t *pressure_pa, int32_t *temp_c_x100);

#endif
