#include "lis2dw12_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int lis2dw12_start(hal_i2c bus, uint8_t address) {
    /* {register, value}: both bytes of a word belong together, 16 g with little noise, 100 Hz */
    static const uint8_t WANTED[][2] = {{0x21, 0x0c}, {0x25, 0x34}, {0x20, 0x54}};
    uint8_t id;
    hal_sleep_ms(21);
    int e = get(bus, address, 0x0f, &id, 1);
    if (e)
        return e;
    if (id != 0x44)
        return HAL_EDATA;
    e = set(bus, address, 0x21, 0x40);
    hal_sleep_ms(1);
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    hal_sleep_ms(30); /* the first sample after a change of the rate is not to be used */
    return e;
}

int lis2dw12_read(hal_i2c bus, uint8_t address, int16_t milli_g[3]) {
    uint8_t in[6];
    int e = get(bus, address, 0x28, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 1.952 mg for each of 14 bits, rounded to the nearest */
        int32_t g = (int16_t)(in[2 * i + 1] << 8 | in[2 * i]) / 4 * 244;
        milli_g[i] = (int16_t)((g + (g < 0 ? -62 : 62)) / 125);
    }
    return HAL_OK;
}
