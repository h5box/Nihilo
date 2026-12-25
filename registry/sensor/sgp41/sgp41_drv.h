/* Portable I2C driver for Sensirion SGP41 VOC + NOx gas sensor (Datasheet v1.0). */
#ifndef SGP41_DRV_H
#define SGP41_DRV_H

#include "hal.h"

#include <stdint.h>

/* Default uncompensated values: 25.00 C and 50.00 %RH (Table 12 p. 15). */
#define SGP41_DEFAULT_CENTI_C 2500
#define SGP41_DEFAULT_CENTI_RH 5000

/* Runs one NOx-pixel conditioning step (0x2612, 50 ms) and returns raw VOC ticks.
 * Per Sec. 3.1 p. 9, call for up to 10 s after power-up or heater-off before measuring NOx. */
int sgp41_conditioning(hal_i2c bus, uint8_t address, int16_t centi_celsius, uint16_t centi_percent, uint16_t *sraw_voc);

/* Measures raw VOC and NOx ticks (0x2619, 50 ms) with CRC-8 verification on both words. */
int sgp41_measure_raw(hal_i2c bus, uint8_t address, int16_t centi_celsius, uint16_t centi_percent, uint16_t *sraw_voc,
                      uint16_t *sraw_nox);

/* Turns the hotplate off (0x3615), entering 34 uA idle mode. */
int sgp41_heater_off(hal_i2c bus, uint8_t address);

#endif
