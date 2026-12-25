/* Portable I2C driver for ST LSM6DSV32X (DS13511 Rev 2, pp. 64-72). */
#include "lsm6dsv32x_drv.h"

static int set_reg(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t val) {
    const uint8_t out[2] = {reg, val};
    return hal_i2c_write(bus, address, out, sizeof out);
}

static int get_regs(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int lsm6dsv32x_start(hal_i2c bus, uint8_t address) {
    /* CTRL8 = 0x0B (bit 3 fixed 1, FS_XL=11 = +/-32 g); CTRL6 = 0x04 (+/-2000 dps); CTRL1/2 = 240 Hz HP. */
    static const uint8_t CFG[][2] = {{0x17u, 0x0Bu}, {0x15u, 0x04u}, {0x10u, 0x07u}, {0x11u, 0x07u}};
    uint8_t id = 0;
    hal_sleep_ms(16);
    int e = get_regs(bus, address, 0x0Fu, &id, 1);
    if (e != HAL_OK)
        return e;
    if (id != LSM6DSV32X_WHO_AM_I_VAL)
        return HAL_EDATA;
    e = set_reg(bus, address, 0x12u, 0x01u); /* SW_RESET (restores BDU|IF_INC=0x44) */
    if (e != HAL_OK)
        return e;
    hal_sleep_ms(1);
    for (unsigned i = 0; i < sizeof CFG / sizeof *CFG; i++) {
        e = set_reg(bus, address, CFG[i][0], CFG[i][1]);
        if (e != HAL_OK)
            return e;
    }
    hal_sleep_ms(48); /* > 40 ms gyro turn-on + 1 sample period at 240 Hz */
    return HAL_OK;
}

static int32_t word_le(const uint8_t *low) {
    return (int16_t)((uint16_t)low[0] | ((uint16_t)low[1] << 8));
}

int lsm6dsv32x_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get_regs(bus, address, 0x22u, in, sizeof in);
    if (e != HAL_OK)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 0.976 mg/LSB (122/125 mg) at +/-32 g and 70 mdps/LSB at +/-2000 dps (Table 3 p. 12). */
        int32_t g = word_le(in + 6 + 2 * i) * 122;
        out->milli_dps[i] = word_le(in + 2 * i) * 70;
        out->milli_g[i] = (int16_t)((g + (g < 0 ? -62 : 62)) / 125);
    }
    return HAL_OK;
}
