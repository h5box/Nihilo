/* Portable C driver for the Everest Semiconductor ES7210 4-channel audio ADC over hal.h I2C. */
#ifndef ES7210_DRV_H
#define ES7210_DRV_H

#include "hal.h"

#include <stdint.h>

enum {
    ES7210_ADDR_00 = 0x40,
    ES7210_ADDR_01 = 0x41,
    ES7210_ADDR_10 = 0x42,
    ES7210_ADDR_11 = 0x43,
    ES7210_CHIP_ID = 0x7210,
};

enum {
    ES7210_REG_RESET = 0x00,
    ES7210_REG_CLK_OFF = 0x01,
    ES7210_REG_MODE_CFG = 0x08,
    ES7210_REG_SDP_CFG1 = 0x11,
    ES7210_REG_SDP_CFG2 = 0x12,
    ES7210_REG_ADC34_MUTE = 0x14,
    ES7210_REG_ADC12_MUTE = 0x15,
    ES7210_REG_CHIP_ID1 = 0x3d,
    ES7210_REG_CHIP_ID0 = 0x3e,
    ES7210_REG_ANALOG = 0x40,
    ES7210_REG_MIC12_BIAS = 0x41,
    ES7210_REG_MIC34_BIAS = 0x42,
    ES7210_REG_MIC1_GAIN = 0x43,
    ES7210_REG_MIC2_GAIN = 0x44,
    ES7210_REG_MIC3_GAIN = 0x45,
    ES7210_REG_MIC4_GAIN = 0x46,
    ES7210_REG_MIC12_PDN = 0x4b,
    ES7210_REG_MIC34_PDN = 0x4c,
};

/* Reads the 16-bit chip ID (0x7210 from 0x3D/0x3E) to verify I2C connectivity. */
int es7210_read_id(hal_i2c bus, uint8_t addr, uint16_t *id);

/* Resets and initializes ES7210 in 24-bit I2S slave mode, enabling MIC1/MIC2 and MICBIAS12. */
int es7210_init(hal_i2c bus, uint8_t addr);

/* Enables a microphone channel (ch = 1..4) and sets PGA gain code (0..14: 0..37.5 dB). */
int es7210_set_gain(hal_i2c bus, uint8_t addr, uint8_t ch, uint8_t gain_code);

/* Mutes or unmutes ADC1 (bit 0) and ADC2 (bit 1). */
int es7210_set_mute12(hal_i2c bus, uint8_t addr, uint8_t mute_mask);

#endif
