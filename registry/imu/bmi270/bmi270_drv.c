#include "bmi270_drv.h"

enum { CHUNK = 32 };

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

static int load(hal_i2c bus, uint8_t address, const uint8_t *config) {
    int e = 0;
    for (unsigned at = 0; !e && at < BMI270_CONFIG_BYTES; at += CHUNK) {
        const uint8_t where[3] = {0x5b, (uint8_t)(at / 2 & 15), (uint8_t)(at / 32)};
        uint8_t out[1 + CHUNK] = {0x5e};
        for (int i = 0; i < CHUNK; i++)
            out[1 + i] = config[at + (unsigned)i];
        e = hal_i2c_write(bus, address, where, sizeof where);
        if (!e)
            e = hal_i2c_write(bus, address, out, sizeof out);
    }
    return e;
}

int bmi270_start(hal_i2c bus, uint8_t address, const uint8_t config[BMI270_CONFIG_BYTES]) {
    /* {register, value}: 100 Hz, 16 g, 200 Hz with little noise, 2000 degrees/s, INT1 push-pull and active high,
     * new data there, all sensors on */
    static const uint8_t WANTED[][2] = {{0x40, 0xa8}, {0x41, 3},    {0x42, 0xe9}, {0x43, 0},
                                        {0x53, 0x0a}, {0x58, 0x04}, {0x7d, 0x0e}};
    uint8_t in;
    hal_sleep_ms(3); /* 2 ms after its supply */
    int e = get(bus, address, 0, &in, 1);
    if (e)
        return e;
    if (in != 0x24)
        return HAL_EDATA;
    e = set(bus, address, 0x7e, 0xb6); /* the configuration may be loaded once after a reset */
    hal_sleep_ms(3);
    if (!e)
        e = set(bus, address, 0x7c, 0); /* no saving of power while it is loaded, and 450 us until it obeys */
    hal_sleep_ms(1);
    if (!e)
        e = set(bus, address, 0x59, 0);
    if (!e)
        e = load(bus, address, config);
    if (!e)
        e = set(bus, address, 0x59, 1);
    hal_sleep_ms(21); /* at most 20 ms */
    if (!e)
        e = get(bus, address, 0x21, &in, 1);
    if (!e && (in & 15) != 1)
        e = HAL_EDATA;
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    hal_sleep_ms(55); /* the gyroscope takes 45 ms, and both a period */
    return e;
}

static int32_t word(const uint8_t *low) {
    return (int16_t)(low[1] << 8 | low[0]);
}

int bmi270_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get(bus, address, 0x0c, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 1/2048 g and 1/16.384 of a degree a second, both rounded to the nearest */
        int32_t g = word(in + 2 * i) * 125, dps = word(in + 6 + 2 * i) * 15625;
        out->milli_g[i] = (int16_t)((g + (g < 0 ? -128 : 128)) / 256);
        out->milli_dps[i] = (dps + (dps < 0 ? -128 : 128)) / 256;
    }
    return HAL_OK;
}

int bmi270_read_temperature(hal_i2c bus, uint8_t address, int32_t *out) {
    uint8_t in[2];
    int e = get(bus, address, 0x22, in, sizeof in);
    if (!e)
        *out = 23000 + word(in) * 125 / 64;
    return e;
}
