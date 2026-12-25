#include "es7210_drv.h"

static int wr(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t val) {
    uint8_t buf[2] = {reg, val};
    return hal_i2c_write(bus, addr, buf, sizeof buf);
}

static int rd(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t *val) {
    return hal_i2c_write_read(bus, addr, &reg, 1, val, 1);
}

int es7210_read_id(hal_i2c bus, uint8_t addr, uint16_t *id) {
    uint8_t hi = 0, lo = 0;
    int e = rd(bus, addr, ES7210_REG_CHIP_ID1, &hi);
    if (e == HAL_OK)
        e = rd(bus, addr, ES7210_REG_CHIP_ID0, &lo);
    if (e != HAL_OK)
        return e;
    *id = (uint16_t)(((uint16_t)hi << 8) | lo);
    return HAL_OK;
}

int es7210_init(hal_i2c bus, uint8_t addr) {
    uint16_t id = 0;
    int e = es7210_read_id(bus, addr, &id);
    if (e != HAL_OK)
        return e;
    if (id != ES7210_CHIP_ID)
        return HAL_EDATA;

    static const uint8_t seq[][2] = {
        {ES7210_REG_RESET, 0xffu},      /* Soft reset */
        {ES7210_REG_RESET, 0x41u},      /* Start chip state machine */
        {ES7210_REG_CLK_OFF, 0x00u},    /* Enable all ADC and SDP clocks */
        {ES7210_REG_MODE_CFG, 0x00u},   /* I2S slave mode */
        {ES7210_REG_SDP_CFG1, 0x00u},   /* 24-bit standard I2S */
        {ES7210_REG_SDP_CFG2, 0x00u},   /* Stereo non-TDM */
        {ES7210_REG_ADC12_MUTE, 0x00u}, /* Unmute ADC1 and ADC2 */
        {ES7210_REG_ANALOG, 0x43u},     /* Power up analog core and VMID */
        {ES7210_REG_MIC12_BIAS, 0x70u}, /* 2.87 V MICBIAS12 */
        {ES7210_REG_MIC34_BIAS, 0x70u}, /* 2.87 V MICBIAS34 */
        {ES7210_REG_MIC1_GAIN, 0x10u},  /* Enable MIC1 PGA, 0 dB */
        {ES7210_REG_MIC2_GAIN, 0x10u},  /* Enable MIC2 PGA, 0 dB */
        {ES7210_REG_MIC12_PDN, 0x00u},  /* Power up MIC1/2 PGA, ADC, MICBIAS12 */
        {ES7210_REG_MIC34_PDN, 0x00u},  /* Power up MIC3/4 PGA, ADC, MICBIAS34 */
    };
    for (size_t i = 0; i < sizeof seq / sizeof seq[0]; i++) {
        e = wr(bus, addr, seq[i][0], seq[i][1]);
        if (e != HAL_OK)
            return e;
    }
    return HAL_OK;
}

int es7210_set_gain(hal_i2c bus, uint8_t addr, uint8_t ch, uint8_t gain_code) {
    if (ch < 1u || ch > 4u || gain_code > 14u)
        return HAL_ERANGE;
    return wr(bus, addr, (uint8_t)(ES7210_REG_MIC1_GAIN + (ch - 1u)), (uint8_t)(0x10u | gain_code));
}

int es7210_set_mute12(hal_i2c bus, uint8_t addr, uint8_t mute_mask) {
    return wr(bus, addr, ES7210_REG_ADC12_MUTE, (uint8_t)(mute_mask & 0x03u));
}
