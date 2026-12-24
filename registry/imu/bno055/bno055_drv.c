#include "bno055_drv.h"

enum { PAGE_ID = 7, DATA = 8, EULER = 0x1a, TEMP = 0x34, CALIB_STAT, UNIT_SEL = 0x3b, OPR_MODE = 0x3d, OFFSETS = 0x55 };

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

static int16_t word(const uint8_t *low) {
    return (int16_t)(low[1] << 8 | low[0]);
}

static int choose(hal_i2c bus, uint8_t address, uint8_t mode) {
    int e = set(bus, address, OPR_MODE, mode);
    hal_sleep_ms(30); /* 19 ms to CONFIGMODE and 7 ms from it are typical */
    return e;
}

int bno055_start(hal_i2c bus, uint8_t address, bno055_mode mode, const bno055_profile *profile) {
    uint8_t id = 0;
    int e = 0;
    /* It says nothing for 400 ms after the supply and for 650 ms after a reset, both typical. */
    for (int i = 0; i < 100; i++) {
        e = get(bus, address, 0, &id, 1);
        if (!e && id == 0xa0)
            break;
        hal_sleep_ms(10);
    }
    if (e)
        return e;
    if (id != 0xa0)
        return HAL_EDATA;
    e = set(bus, address, PAGE_ID, 0);
    if (!e)
        e = choose(bus, address, 0);
    if (!e)
        e = set(bus, address, UNIT_SEL, 0x81); /* Android's signs, mg, degrees, Celsius */
    for (unsigned i = 0; !e && profile && i < sizeof profile->bytes; i++)
        e = set(bus, address, (uint8_t)(OFFSETS + i), profile->bytes[i]);
    return e ? e : choose(bus, address, (uint8_t)mode);
}

int bno055_read_attitude(hal_i2c bus, uint8_t address, bno055_attitude *out) {
    uint8_t in[20];
    int e = get(bus, address, EULER, in, sizeof in);
    if (e)
        return e;
    out->heading = word(in);
    out->roll = word(in + 2);
    out->pitch = word(in + 4);
    for (int i = 0; i < 4; i++)
        out->quaternion[i] = word(in + 6 + 2 * i);
    for (int i = 0; i < 3; i++)
        out->milli_g[i] = word(in + 14 + 2 * i);
    return HAL_OK;
}

int bno055_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[18];
    int e = get(bus, address, DATA, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        int32_t dps = word(in + 12 + 2 * i) * 125; /* 1/16 of a degree a second */
        out->milli_g[i] = word(in + 2 * i);
        out->milli_dps[i] = (dps + (dps < 0 ? -1 : 1)) / 2;
    }
    return HAL_OK;
}

int bno055_read_temperature(hal_i2c bus, uint8_t address, int8_t *out) {
    uint8_t in;
    int e = get(bus, address, TEMP, &in, 1);
    if (!e)
        *out = (int8_t)in;
    return e;
}

int bno055_calibration(hal_i2c bus, uint8_t address, uint8_t *out) {
    uint8_t in;
    int e = get(bus, address, CALIB_STAT, &in, 1);
    if (!e)
        *out = in;
    return e;
}

int bno055_save(hal_i2c bus, uint8_t address, bno055_profile *out) {
    uint8_t mode;
    bno055_profile found;
    int e = get(bus, address, OPR_MODE, &mode, 1);
    if (!e)
        e = choose(bus, address, 0);
    if (e)
        return e;
    e = get(bus, address, OFFSETS, found.bytes, sizeof found.bytes);
    int back = choose(bus, address, mode & 15);
    if (!e && !back)
        *out = found;
    return e ? e : back;
}
