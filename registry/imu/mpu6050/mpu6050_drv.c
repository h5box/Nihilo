#include "mpu6050_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int mpu6050_start(hal_i2c bus, uint8_t address) {
    /* {register, value}: awake with the clock of a gyroscope, 1 kHz / 5, 44 Hz, 2000 degrees/s, 16 g,
     * a pulse for each sample */
    static const uint8_t WANTED[][2] = {{0x6b, 0x01}, {0x19, 4}, {0x1a, 3}, {0x1b, 0x18}, {0x1c, 0x18}, {0x38, 1}};
    uint8_t id;
    hal_sleep_ms(100); /* the documents do not say how long it takes to start, nor to reset */
    int e = get(bus, address, 0x75, &id, 1);
    if (e)
        return e;
    if (id != 0x68)
        return HAL_EDATA;
    e = set(bus, address, 0x6b, 0x80);
    hal_sleep_ms(100);
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    hal_sleep_ms(40); /* the gyroscope takes 30 ms and a period */
    return e;
}

static int32_t word(const uint8_t *high) {
    return (int16_t)(high[0] << 8 | high[1]);
}

int mpu6050_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[14];
    int e = get(bus, address, 0x3b, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 1/2048 g and 1/16.4 of a degree a second, both rounded to the nearest */
        int32_t g = word(in + 2 * i) * 125, dps = word(in + 8 + 2 * i) * 2500;
        out->milli_g[i] = (int16_t)((g + (g < 0 ? -128 : 128)) / 256);
        out->milli_dps[i] = (dps + (dps < 0 ? -20 : 20)) / 41;
    }
    return HAL_OK;
}

int mpu6050_read_temperature(hal_i2c bus, uint8_t address, int32_t *out) {
    uint8_t in[2];
    int e = get(bus, address, 0x41, in, sizeof in);
    if (!e)
        *out = word(in) * 50 / 17 + 36530;
    return e;
}
