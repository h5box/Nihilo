#include "lis2mdl_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int lis2mdl_start(hal_i2c bus, uint8_t address) {
    /* {register, value}: both bytes of a word belong together, error taken away, temperature
     * compensated, 100 times a second */
    static const uint8_t WANTED[][2] = {{0x62, 0x10}, {0x61, 0x02}, {0x60, 0x8c}};
    uint8_t id;
    int e = get(bus, address, 0x4f, &id, 1);
    if (!e && id != 0x40)
        e = HAL_EDATA;
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    if (!e)
        hal_sleep_ms(25); /* 9.4 ms and one period to turn on */
    return e;
}

int lis2mdl_read(hal_i2c bus, uint8_t address, field_sample *out) {
    uint8_t in[6];
    int e = get(bus, address, 0x68 | 0x80, in, sizeof in);
    for (int i = 0; !e && i < 3; i++)
        out->nanotesla[i] = (int16_t)(in[2 * i + 1] << 8 | in[2 * i]) * 150;
    return e;
}
