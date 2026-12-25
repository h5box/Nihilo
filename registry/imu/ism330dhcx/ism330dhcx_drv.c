/* Portable I2C driver for ST ISM330DHCX (DS13012 Rev 7, pp. 48-57). */
#include "ism330dhcx_drv.h"

static int set_reg(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t val) {
    const uint8_t out[2] = {reg, val};
    return hal_i2c_write(bus, address, out, sizeof out);
}

static int get_regs(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int ism330dhcx_start(hal_i2c bus, uint8_t address) {
    /* CTRL3_C = BDU|IF_INC (0x44); CTRL1_XL = 208 Hz, FS=01 (+/-16 g); CTRL2_G = 208 Hz, FS=11 (+/-2000 dps). */
    static const uint8_t CFG[][2] = {{0x12u, 0x44u}, {0x10u, 0x54u}, {0x11u, 0x5Cu}};
    uint8_t id = 0;
    hal_sleep_ms(12); /* > 10 ms boot time (Table 3 p. 13) */
    int e = get_regs(bus, address, 0x0Fu, &id, 1);
    if (e != HAL_OK)
        return e;
    if (id != ISM330DHCX_WHO_AM_I_VAL)
        return HAL_EDATA;
    e = set_reg(bus, address, 0x12u, 0x01u); /* SW_RESET */
    if (e != HAL_OK)
        return e;
    hal_sleep_ms(1);
    for (unsigned i = 0; i < sizeof CFG / sizeof *CFG; i++) {
        e = set_reg(bus, address, CFG[i][0], CFG[i][1]);
        if (e != HAL_OK)
            return e;
    }
    hal_sleep_ms(45); /* > 35 ms gyro turn-on + 1 sample period at 208 Hz */
    return HAL_OK;
}

static int32_t word_le(const uint8_t *low) {
    return (int16_t)((uint16_t)low[0] | ((uint16_t)low[1] << 8));
}

int ism330dhcx_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get_regs(bus, address, 0x22u, in, sizeof in);
    if (e != HAL_OK)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 0.488 mg/LSB (61/125 mg) and 70 mdps/LSB (Table 2 pp. 10-11). */
        int32_t g = word_le(in + 6 + 2 * i) * 61;
        out->milli_dps[i] = word_le(in + 2 * i) * 70;
        out->milli_g[i] = (int16_t)((g + (g < 0 ? -62 : 62)) / 125);
    }
    return HAL_OK;
}
