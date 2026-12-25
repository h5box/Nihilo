#include "es8311_drv.h"

static int wr(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t val) {
    uint8_t buf[2] = {reg, val};
    return hal_i2c_write(bus, addr, buf, sizeof buf);
}

static int rd(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t *val) {
    return hal_i2c_write_read(bus, addr, &reg, 1, val, 1);
}

int es8311_read_id(hal_i2c bus, uint8_t addr, uint16_t *id) {
    uint8_t hi = 0, lo = 0;
    int e = rd(bus, addr, ES8311_REG_CHIP_ID1, &hi);
    if (e == HAL_OK)
        e = rd(bus, addr, ES8311_REG_CHIP_ID2, &lo);
    if (e != HAL_OK)
        return e;
    *id = (uint16_t)(((uint16_t)hi << 8) | lo);
    return HAL_OK;
}

int es8311_init(hal_i2c bus, uint8_t addr) {
    uint16_t id = 0;
    int e = es8311_read_id(bus, addr, &id);
    if (e != HAL_OK)
        return e;
    if (id != ES8311_CHIP_ID)
        return HAL_EDATA;

    static const uint8_t seq[][2] = {
        {ES8311_REG_RESET, 0x1fu},   /* Soft reset */
        {ES8311_REG_RESET, 0x80u},   /* CSM_ON, I2S slave */
        {ES8311_REG_CLK1, 0x3fu},    /* Enable MCLK, BCLK, ADC & DAC clocks */
        {ES8311_REG_CLK2, 0x00u},    /* Pre-divider 1 */
        {ES8311_REG_CLK3, 0x10u},    /* ADC OSR */
        {ES8311_REG_CLK4, 0x10u},    /* DAC OSR */
        {ES8311_REG_CLK5, 0x00u},    /* ADC/DAC divider 1 */
        {ES8311_REG_SDP_IN, 0x00u},  /* 24-bit I2S DAC input */
        {ES8311_REG_SDP_OUT, 0x00u}, /* 24-bit I2S ADC output */
        {ES8311_REG_SYS_0D, 0x01u},  /* Power up analog and VMID */
        {ES8311_REG_SYS_0E, 0x02u},  /* Power up PGA and ADC */
        {ES8311_REG_SYS_12, 0x00u},  /* Power up DAC */
        {ES8311_REG_SYS_13, 0x10u},  /* Enable output driver */
        {ES8311_REG_SYS_14, 0x10u},  /* MIC1 differential input, 0 dB PGA */
        {ES8311_REG_ADC_VOL, 0xbfu}, /* 0 dB ADC volume */
        {ES8311_REG_DAC_31, 0x00u},  /* Unmute DAC */
        {ES8311_REG_DAC_VOL, 0xbfu}, /* 0 dB DAC volume */
    };
    for (size_t i = 0; i < sizeof seq / sizeof seq[0]; i++) {
        e = wr(bus, addr, seq[i][0], seq[i][1]);
        if (e != HAL_OK)
            return e;
    }
    return HAL_OK;
}

int es8311_set_mic_gain_db(hal_i2c bus, uint8_t addr, uint8_t db) {
    uint8_t step = (uint8_t)(db / 3u);
    if (step > 10u)
        step = 10u;
    return wr(bus, addr, ES8311_REG_SYS_14, (uint8_t)(0x10u | step));
}

int es8311_set_adc_volume(hal_i2c bus, uint8_t addr, uint8_t vol) {
    return wr(bus, addr, ES8311_REG_ADC_VOL, vol);
}

int es8311_set_dac_volume(hal_i2c bus, uint8_t addr, uint8_t vol) {
    return wr(bus, addr, ES8311_REG_DAC_VOL, vol);
}

int es8311_set_dac_mute(hal_i2c bus, uint8_t addr, bool mute) {
    return wr(bus, addr, ES8311_REG_DAC_31, mute ? 0x60u : 0x00u);
}
