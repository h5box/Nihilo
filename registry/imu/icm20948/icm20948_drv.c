#include "icm20948_drv.h"

#define MAGNETOMETER 0x0c

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int icm20948_start(hal_i2c bus, uint8_t address) {
    /* {register, value}: awake with the best clock; bank 2: 1125 Hz / 5, 51 Hz, 2000 degrees/s, 16 g; bank 0: the
     * magnetometer on our bus, a pulse for each sample */
    static const uint8_t WANTED[][2] = {{0x06, 0x01}, {0x7f, 0x20}, {0x00, 4},    {0x01, 0x1f}, {0x10, 0},
                                        {0x11, 4},    {0x14, 0x1f}, {0x7f, 0x00}, {0x0f, 0x02}, {0x11, 1}};
    uint8_t id;
    hal_sleep_ms(100); /* table 5: the slowest piece */
    int e = set(bus, address, 0x7f, 0);
    if (!e)
        e = get(bus, address, 0x00, &id, 1);
    if (e)
        return e;
    if (id != 0xea)
        return HAL_EDATA;
    e = set(bus, address, 0x06, 0x80);
    hal_sleep_ms(100); /* the datasheet does not say how long a reset takes */
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    if (!e)
        e = get(bus, MAGNETOMETER, 0x01, &id, 1);
    if (!e && id != 0x09)
        e = HAL_EDATA;
    if (!e)
        e = set(bus, MAGNETOMETER, 0x32, 1); /* it does not take part in the reset of the other chip */
    hal_sleep_ms(1);
    if (!e)
        e = set(bus, MAGNETOMETER, 0x31, 8);
    hal_sleep_ms(49); /* the gyroscope takes 35 ms and a period */
    return e;
}

static int32_t word(const uint8_t *high) {
    return (int16_t)(high[0] << 8 | high[1]);
}

int icm20948_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get(bus, address, 0x2d, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 1/2048 g and 1/16.4 of a degree a second, both rounded to the nearest */
        int32_t g = word(in + 2 * i) * 125, dps = word(in + 6 + 2 * i) * 2500;
        out->milli_g[i] = (int16_t)((g + (g < 0 ? -128 : 128)) / 256);
        out->milli_dps[i] = (dps + (dps < 0 ? -20 : 20)) / 41;
    }
    return HAL_OK;
}

int icm20948_read_field(hal_i2c bus, field_sample *out) {
    uint8_t in[8]; /* up to ST2, which lets go of the sample */
    int e = get(bus, MAGNETOMETER, 0x11, in, sizeof in);
    if (e)
        return e;
    if (in[7] & 8)
        return HAL_EDATA;
    for (int i = 0; i < 3; i++) {
        int32_t field = (int16_t)(in[2 * i + 1] << 8 | in[2 * i]) * 150;
        out->nanotesla[i] = i ? -field : field;
    }
    return HAL_OK;
}

int icm20948_read_temperature(hal_i2c bus, uint8_t address, int32_t *out) {
    uint8_t in[2];
    int e = get(bus, address, 0x39, in, sizeof in);
    if (!e)
        *out = word(in) * 1000 / 334 + 21000; /* 333.87 to the degree */
    return e;
}
