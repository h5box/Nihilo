/* Portable I2C driver for Vishay VEML6040 RGBW colour sensor (Doc. 84276 Rev. 1.7). */
#ifndef VEML6040_DRV_H
#define VEML6040_DRV_H

#include "hal.h"

#include <stdbool.h>
#include <stdint.h>

/* Integration time codes (Table 2-2 p. 8). */
enum {
    VEML6040_IT_40MS = 0,
    VEML6040_IT_80MS = 1,
    VEML6040_IT_160MS = 2,
    VEML6040_IT_320MS = 3,
    VEML6040_IT_640MS = 4,
    VEML6040_IT_1280MS = 5,
};

typedef struct {
    uint16_t red;
    uint16_t green;
    uint16_t blue;
    uint16_t white;
} veml6040_rgbw;

/* Configures VEML6040 integration time (0..5), force mode (true = active-force), trigger pulse,
 * and shutdown (true = sleep). Wait at least the chosen integration time before reading data. */
int veml6040_config(hal_i2c bus, uint8_t address, uint8_t it_code, bool force_mode, bool trigger, bool shutdown);

/* Reads all four 16-bit RGBW channels via LSB-first repeated-START word transfers. */
int veml6040_read_rgbw(hal_i2c bus, uint8_t address, veml6040_rgbw *out);

/* Converts raw green counts to millilux using Table 6 sensitivity for the chosen it_code (0..5). */
uint32_t veml6040_green_millilux(uint16_t green_counts, uint8_t it_code);

#endif
