#include "lsm6dsv_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int lsm6dsv_start(hal_i2c bus, uint8_t address) {
    /* {register, value}: 16 g, 2000 degrees/s, both at 240 Hz; both bytes of a word
     * belong together since the reset */
    static const uint8_t WANTED[][2] = {{0x17, 0x03}, {0x15, 0x04}, {0x10, 0x07}, {0x11, 0x07}};
    uint8_t id;
    hal_sleep_ms(15);
    int e = get(bus, address, 0x0f, &id, 1);
    if (e)
        return e;
    if (id != 0x70)
        return HAL_EDATA;
    e = set(bus, address, 0x12, 1);
    hal_sleep_ms(1);
    for (unsigned i = 0; !e && i < sizeof WANTED / sizeof *WANTED; i++)
        e = set(bus, address, WANTED[i][0], WANTED[i][1]);
    hal_sleep_ms(41); /* the gyroscope takes 30 ms and a period */
    return e;
}

static int32_t word(const uint8_t *low) {
    return (int16_t)(low[1] << 8 | low[0]);
}

int lsm6dsv_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get(bus, address, 0x22, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 0.488 mg, rounded to the nearest, and 70 thousandths of a degree a second */
        int32_t g = word(in + 6 + 2 * i) * 61;
        out->milli_dps[i] = word(in + 2 * i) * 70;
        out->milli_g[i] = (int16_t)((g + (g < 0 ? -62 : 62)) / 125);
    }
    return HAL_OK;
}
