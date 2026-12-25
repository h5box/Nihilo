/* Portable I2C driver for STMicroelectronics LPS22HH barometer & temperature sensor. */
#include "lps22hh_drv.h"

enum {
    REG_WHO_AM_I = 0x0F,
    REG_CTRL_REG1 = 0x10,
    REG_CTRL_REG2 = 0x11,
    REG_CTRL_REG3 = 0x12,
    REG_STATUS = 0x27,
    REG_PRESS_OUT_XL = 0x28,
};

static int rd(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t *buf, size_t n) {
    return hal_i2c_write_read(bus, addr, &reg, 1, buf, n);
}

static int wr8(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t val) {
    uint8_t buf[2] = {reg, val};
    return hal_i2c_write(bus, addr, buf, sizeof buf);
}

int lps22hh_init(hal_i2c bus, uint8_t address, uint8_t odr_code, bool drdy_int) {
    if (odr_code > 7u)
        return HAL_ERANGE;
    uint8_t id = 0u;
    int e = rd(bus, address, REG_WHO_AM_I, &id, 1);
    if (e)
        return e;
    if (id != LPS22HH_WHO_AM_I_VAL)
        return HAL_EDATA;
    /* CTRL_REG2: IF_ADD_INC=1 (0x10), push-pull active-high INT_DRDY. */
    e = wr8(bus, address, REG_CTRL_REG2, 0x10u);
    if (!e)
        e = wr8(bus, address, REG_CTRL_REG3, drdy_int ? 0x04u : 0x00u);
    /* CTRL_REG1: ODR[2:0] in bits [6:4], BDU=1 (bit 1). */
    if (!e)
        e = wr8(bus, address, REG_CTRL_REG1, (uint8_t)((odr_code << 4) | 0x02u));
    return e;
}

int lps22hh_trigger_oneshot(hal_i2c bus, uint8_t address) {
    return wr8(bus, address, REG_CTRL_REG2, 0x11u); /* IF_ADD_INC | ONE_SHOT */
}

int lps22hh_data_ready(hal_i2c bus, uint8_t address, bool *ready) {
    if (!ready)
        return HAL_ERANGE;
    uint8_t st = 0u;
    int e = rd(bus, address, REG_STATUS, &st, 1);
    if (!e)
        *ready = (st & 0x01u) != 0u;
    return e;
}

int lps22hh_read(hal_i2c bus, uint8_t address, int32_t *pressure_pa, int16_t *temp_centi_c) {
    if (!pressure_pa || !temp_centi_c)
        return HAL_ERANGE;
    uint8_t raw[5] = {0};
    int e = rd(bus, address, REG_PRESS_OUT_XL, raw, sizeof raw);
    if (e)
        return e;
    int32_t p24 = (int32_t)((uint32_t)raw[0] | ((uint32_t)raw[1] << 8) | ((uint32_t)raw[2] << 16));
    if (p24 & 0x800000L)
        p24 -= 0x1000000L;
    /* 4096 LSB/hPa = 40.96 LSB/Pa -> Pa = (p24 * 100 + 2048) / 4096. */
    int64_t num = (int64_t)p24 * 100;
    *pressure_pa = (int32_t)((num >= 0 ? (num + 2048) : (num - 2048)) / 4096);
    *temp_centi_c = (int16_t)((uint16_t)raw[3] | ((uint16_t)raw[4] << 8));
    return HAL_OK;
}
