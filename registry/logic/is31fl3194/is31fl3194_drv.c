/* Portable I2C driver for Lumissil IS31FL3194 3-channel RGB LED driver (Rev C). */
#include "is31fl3194_drv.h"

enum {
    REG_PRODUCT_ID = 0x00,
    REG_OP_CONFIG = 0x01,
    REG_OUT_ENABLE = 0x02,
    REG_CURRENT_BAND = 0x03,
    REG_OUT1_CL = 0x10,
    REG_OUT2_CL = 0x21,
    REG_OUT3_CL = 0x32,
    REG_COLOR_UPDATE = 0x40,
    REG_RESET = 0x4F,
    KEY_LATCH = 0xC5,
};

static int wr8(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t val) {
    uint8_t buf[2] = {reg, val};
    return hal_i2c_write(bus, addr, buf, sizeof buf);
}

int is31fl3194_init(hal_i2c bus, uint8_t address) {
    uint8_t reg = REG_PRODUCT_ID, id = 0u;
    int e = hal_i2c_write_read(bus, address, &reg, 1, &id, 1);
    if (e)
        return e;
    if (id != IS31FL3194_PRODUCT_ID)
        return HAL_EDATA;
    e = wr8(bus, address, REG_RESET, KEY_LATCH);
    if (!e)
        e = wr8(bus, address, REG_OP_CONFIG, 0x01u); /* SSD=1 normal, Current Level mode */
    if (!e)
        e = wr8(bus, address, REG_OUT_ENABLE, 0x07u); /* EN1..EN3 enabled */
    return e;
}

int is31fl3194_set_band(hal_i2c bus, uint8_t address, uint8_t band1, uint8_t band2, uint8_t band3) {
    uint8_t val = (uint8_t)((band1 & 3u) | ((band2 & 3u) << 2) | ((band3 & 3u) << 4));
    return wr8(bus, address, REG_CURRENT_BAND, val);
}

int is31fl3194_set_rgb(hal_i2c bus, uint8_t address, uint8_t out1, uint8_t out2, uint8_t out3) {
    int e = wr8(bus, address, REG_OUT1_CL, out1);
    if (!e)
        e = wr8(bus, address, REG_OUT2_CL, out2);
    if (!e)
        e = wr8(bus, address, REG_OUT3_CL, out3);
    if (!e)
        e = wr8(bus, address, REG_COLOR_UPDATE, KEY_LATCH);
    return e;
}
