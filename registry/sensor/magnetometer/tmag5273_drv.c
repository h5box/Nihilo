#include "tmag5273_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int tmag5273_start(hal_i2c bus, uint8_t address) {
    /* {register, value}: 32 samples in one, x y and z, 80 mT, over and over */
    static const uint8_t WANTED[][2] = {{0x00, 0x14}, {0x02, 0x70}, {0x03, 0x03}, {0x01, 0x02}};
    uint8_t id[2];
    hal_sleep_ms(1);
    int e = get(bus, address, 0x0e, id, 2);
    if (!e && (id[0] != 0x49 || id[1] != 0x54))
        e = HAL_EDATA;
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    if (!e)
        hal_sleep_ms(3);
    return e;
}

int tmag5273_read(hal_i2c bus, uint8_t address, field_sample *out) {
    uint8_t in[6];
    int e = get(bus, address, 0x12, in, sizeof in);
    /* 410 counts are 1 mT */
    for (int i = 0; !e && i < 3; i++)
        out->nanotesla[i] = (int16_t)(in[2 * i] << 8 | in[2 * i + 1]) * 2439;
    return e;
}
