/* Portable I2C driver for Vishay VEML6040 RGBW colour sensor. */
#include "veml6040_drv.h"

enum {
    CMD_CONF = 0x00,
    CMD_R_DATA = 0x08,
    CMD_G_DATA = 0x09,
    CMD_B_DATA = 0x0A,
    CMD_W_DATA = 0x0B,
};

static int rd16_le(hal_i2c bus, uint8_t addr, uint8_t cmd, uint16_t *out) {
    uint8_t b[2] = {0};
    int e = hal_i2c_write_read(bus, addr, &cmd, 1, b, sizeof b);
    if (!e)
        *out = (uint16_t)((uint16_t)b[0] | ((uint16_t)b[1] << 8));
    return e;
}

int veml6040_config(hal_i2c bus, uint8_t address, uint8_t it_code, bool force_mode, bool trigger, bool shutdown) {
    if (it_code > VEML6040_IT_1280MS)
        return HAL_ERANGE;
    uint8_t lo =
        (uint8_t)((it_code << 4) | (trigger ? 0x04u : 0u) | (force_mode ? 0x02u : 0u) | (shutdown ? 0x01u : 0u));
    uint8_t frame[3] = {CMD_CONF, lo, 0x00u};
    return hal_i2c_write(bus, address, frame, sizeof frame);
}

int veml6040_read_rgbw(hal_i2c bus, uint8_t address, veml6040_rgbw *out) {
    if (!out)
        return HAL_ERANGE;
    int e = rd16_le(bus, address, CMD_R_DATA, &out->red);
    if (!e)
        e = rd16_le(bus, address, CMD_G_DATA, &out->green);
    if (!e)
        e = rd16_le(bus, address, CMD_B_DATA, &out->blue);
    if (!e)
        e = rd16_le(bus, address, CMD_W_DATA, &out->white);
    return e;
}

uint32_t veml6040_green_millilux(uint16_t green_counts, uint8_t it_code) {
    /* Table 6 p. 9: 251.68 mLux/count at IT=0 (40 ms), halving per IT step. */
    if (it_code > VEML6040_IT_1280MS)
        return 0u;
    uint64_t num = (uint64_t)green_counts * 251680u;
    uint64_t den = 1000u << it_code;
    return (uint32_t)((num + den / 2u) / den);
}
