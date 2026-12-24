#include "qmi8658_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int qmi8658_start(hal_i2c bus, uint8_t address) {
    /* {register, value}: one register after the other, 16 g, 2048 degrees/s, both on */
    static const uint8_t WANTED[][2] = {{0x02, 0x60}, {0x03, 0x35}, {0x04, 0x75}, {0x08, 0x03}};
    uint8_t id;
    hal_sleep_ms(17);
    int e = get(bus, address, 0x00, &id, 1);
    if (e)
        return e;
    if (id != 0x05)
        return HAL_EDATA;
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    hal_sleep_ms(173); /* the gyroscope takes 150 ms and three periods */
    return e;
}

static int32_t word(const uint8_t *low) {
    return (int16_t)(low[1] << 8 | low[0]);
}

int qmi8658_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get(bus, address, 0x35, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 1/2048 g, rounded to the nearest, and 1/16 of a degree a second */
        int32_t g = word(in + 2 * i) * 125;
        out->milli_g[i] = (int16_t)((g + (g < 0 ? -128 : 128)) / 256);
        out->milli_dps[i] = word(in + 6 + 2 * i) * 125 / 2;
    }
    return HAL_OK;
}
