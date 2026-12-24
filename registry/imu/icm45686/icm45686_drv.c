#include "icm45686_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

/* A register behind the registers: address and value go out in one piece. */
static int set_inner(hal_i2c bus, uint8_t address, uint16_t reg, uint8_t value) {
    const uint8_t out[4] = {0x7c, (uint8_t)(reg >> 8), (uint8_t)reg, value};
    int e = hal_i2c_write(bus, address, out, 4);
    hal_delay_us(4);
    return e;
}

int icm45686_start(hal_i2c bus, uint8_t address) {
    uint8_t id;
    hal_sleep_ms(2);
    int e = get(bus, address, 0x72, &id, 1);
    if (e)
        return e;
    if (id != 0xe9)
        return HAL_EDATA;
    e = set(bus, address, 0x7f, 2);
    hal_sleep_ms(2);
    static const uint8_t SETUP[][2] = {
        {0x16, 0x00}, /* INT1 may be changed only while nothing raises it, and a reset leaves one cause */
        {0x18, 0x01}, /* pushes and pulls, a pulse upwards */
        {0x16, 0x04}, /* for each sample */
        {0x1b, 0x16}, /* 16 g, 800 Hz */
        {0x1c, 0x16}, /* 2000 degrees/s, 800 Hz */
    };
    for (unsigned i = 0; !e && i < sizeof SETUP / sizeof *SETUP; i++)
        e = set(bus, address, SETUP[i][0], SETUP[i][1]);
    /* A quarter of the rate passes; bit 7 belongs to the other interface and stays as it was. */
    if (!e)
        e = set_inner(bus, address, 0xa4ac, 0x81);
    if (!e)
        e = set_inner(bus, address, 0xa583, 0x01);
    if (!e)
        e = set(bus, address, 0x10, 0x0f);
    hal_sleep_ms(37); /* the gyroscope takes 35 ms, and then a sample */
    return e;
}

static int32_t word(const uint8_t *low) {
    return (int16_t)(low[1] << 8 | low[0]);
}

int icm45686_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get(bus, address, 0x00, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 16000 / 32768 and 2000000 / 32768, rounded to the nearest */
        out->milli_g[i] = (int16_t)((word(in + 2 * i) * 125 + 128) >> 8);
        out->milli_dps[i] = (word(in + 6 + 2 * i) * 15625 + 128) >> 8;
    }
    return HAL_OK;
}
