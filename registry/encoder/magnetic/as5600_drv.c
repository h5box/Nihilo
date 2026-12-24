#include "as5600_drv.h"

enum { ZPOS = 0x01, STATUS = 0x0b, RAW_ANGLE = 0x0c, ANGLE = 0x0e };

static int word(hal_i2c bus, uint8_t address, uint8_t reg, uint16_t *out) {
    uint8_t in[2];
    int e = hal_i2c_write_read(bus, address, &reg, 1, in, sizeof in);
    if (!e)
        *out = (uint16_t)((in[0] & 15) << 8 | in[1]);
    return e;
}

int as5600_read(hal_i2c bus, uint8_t address, uint16_t *out) {
    return word(bus, address, ANGLE, out);
}

int as5600_check(hal_i2c bus, uint8_t address) {
    const uint8_t reg = STATUS;
    uint8_t in;
    int e = hal_i2c_write_read(bus, address, &reg, 1, &in, 1);
    if (e)
        return e;
    return !(in & 0x20) ? AS5600_NO_MAGNET : in & 0x10 ? AS5600_WEAK : in & 0x08 ? AS5600_STRONG : AS5600_GOOD;
}

int as5600_zero(hal_i2c bus, uint8_t address) {
    uint16_t raw;
    int e = word(bus, address, RAW_ANGLE, &raw);
    if (e)
        return e;
    const uint8_t out[3] = {ZPOS, (uint8_t)(raw >> 8), (uint8_t)raw};
    e = hal_i2c_write(bus, address, out, sizeof out);
    hal_sleep_ms(1);
    return e;
}
