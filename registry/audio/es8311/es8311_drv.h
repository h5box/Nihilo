/* Portable C driver for the Everest Semiconductor ES8311 mono audio CODEC over hal.h I2C. */
#ifndef ES8311_DRV_H
#define ES8311_DRV_H

#include "hal.h"

#include <stdint.h>

enum {
    ES8311_ADDR_LOW = 0x18,
    ES8311_ADDR_HIGH = 0x19,
    ES8311_CHIP_ID = 0x8311,
};

enum {
    ES8311_REG_RESET = 0x00,
    ES8311_REG_CLK1 = 0x01,
    ES8311_REG_CLK2 = 0x02,
    ES8311_REG_CLK3 = 0x03,
    ES8311_REG_CLK4 = 0x04,
    ES8311_REG_CLK5 = 0x05,
    ES8311_REG_SDP_IN = 0x09,
    ES8311_REG_SDP_OUT = 0x0a,
    ES8311_REG_SYS_0D = 0x0d,
    ES8311_REG_SYS_0E = 0x0e,
    ES8311_REG_SYS_12 = 0x12,
    ES8311_REG_SYS_13 = 0x13,
    ES8311_REG_SYS_14 = 0x14,
    ES8311_REG_ADC_VOL = 0x17,
    ES8311_REG_DAC_31 = 0x31,
    ES8311_REG_DAC_VOL = 0x32,
    ES8311_REG_CHIP_ID1 = 0xfd,
    ES8311_REG_CHIP_ID2 = 0xfe,
};

/* Reads the 16-bit chip ID (0x8311) to verify I2C communication. */
int es8311_read_id(hal_i2c bus, uint8_t addr, uint16_t *id);

/* Resets and configures ES8311 in 24-bit I2S slave mode with ADC and DAC enabled at 0 dB volume. */
int es8311_init(hal_i2c bus, uint8_t addr);

/* Sets analog microphone PGA gain in 3 dB steps (0..30 dB, clamped to 30 dB). */
int es8311_set_mic_gain_db(hal_i2c bus, uint8_t addr, uint8_t db);

/* Sets ADC digital volume register (0x00 = -95.5 dB, 0xBF = 0 dB, 0xFF = +32 dB). */
int es8311_set_adc_volume(hal_i2c bus, uint8_t addr, uint8_t vol);

/* Sets DAC digital volume register (0x00 = -95.5 dB, 0xBF = 0 dB, 0xFF = +32 dB). */
int es8311_set_dac_volume(hal_i2c bus, uint8_t addr, uint8_t vol);

/* Mutes or unmutes the DAC output path. */
int es8311_set_dac_mute(hal_i2c bus, uint8_t addr, bool mute);

#endif
