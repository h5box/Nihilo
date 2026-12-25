/* Portable I2C driver for Texas Instruments HDC1080 humidity & temperature sensor. */
#include "hdc1080_drv.h"

enum {
    REG_TEMP = 0x00,
    REG_CONFIG = 0x02,
    REG_MFR_ID = 0xFE,
    REG_DEV_ID = 0xFF,
};

static int rd16(hal_i2c bus, uint8_t addr, uint8_t reg, uint16_t *out) {
    uint8_t b[2] = {0};
    int e = hal_i2c_write_read(bus, addr, &reg, 1, b, sizeof b);
    if (!e)
        *out = (uint16_t)((uint16_t)b[0] << 8 | b[1]);
    return e;
}

int hdc1080_init(hal_i2c bus, uint8_t address) {
    uint16_t mfr = 0u, dev = 0u;
    int e = rd16(bus, address, REG_MFR_ID, &mfr);
    if (!e)
        e = rd16(bus, address, REG_DEV_ID, &dev);
    if (e)
        return e;
    if (mfr != HDC1080_MFR_ID_VAL || dev != HDC1080_DEV_ID_VAL)
        return HAL_EDATA;
    /* MODE=1 (bit 12): sequential T then RH, 14-bit resolution for both. */
    uint8_t cfg[3] = {REG_CONFIG, 0x10u, 0x00u};
    return hal_i2c_write(bus, address, cfg, sizeof cfg);
}

int hdc1080_read(hal_i2c bus, uint8_t address, int16_t *temp_centi_c, uint16_t *rh_centi_pct) {
    if (!temp_centi_c || !rh_centi_pct)
        return HAL_ERANGE;
    uint8_t ptr = REG_TEMP;
    int e = hal_i2c_write(bus, address, &ptr, 1);
    if (e)
        return e;
    /* 14-bit TEMPCT (6.35 ms) + 14-bit RHCT (6.50 ms) = 12.85 ms typ -> wait 15 ms. */
    hal_sleep_ms(15);
    uint8_t b[4] = {0};
    e = hal_i2c_read(bus, address, b, sizeof b);
    if (e)
        return e;
    uint32_t t_raw = ((uint32_t)b[0] << 8) | b[1];
    uint32_t h_raw = ((uint32_t)b[2] << 8) | b[3];
    int32_t tc = (int32_t)((t_raw * 16500u + 32768u) >> 16) - 4000;
    uint32_t rh = (h_raw * 10000u + 32768u) >> 16;
    *temp_centi_c = (int16_t)tc;
    *rh_centi_pct = (uint16_t)rh;
    return HAL_OK;
}
