#include "icm42688_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int icm42688_start(hal_i2c bus, uint8_t address) {
    uint8_t id;
    hal_sleep_ms(2);
    /* Whoever was here before a reset of the controller may have left another bank. */
    int e = set(bus, address, 0x76, 0);
    if (!e)
        e = get(bus, address, 0x75, &id, 1);
    if (e)
        return e;
    if (id != 0x47)
        return HAL_EDATA;
    e = set(bus, address, 0x11, 1);
    hal_sleep_ms(2);
    /* The ranges and rates that a reset leaves are those that are wanted. */
    if (!e)
        e = set(bus, address, 0x4e, 0x0f);
    hal_sleep_ms(41); /* the gyroscope takes 30 ms and may not be turned off before 45 */
    return e;
}

static int32_t word(const uint8_t *high) {
    return (int16_t)(high[0] << 8 | high[1]);
}

int icm42688_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t in[12];
    int e = get(bus, address, 0x1f, in, sizeof in);
    if (e)
        return e;
    for (int i = 0; i < 3; i++) {
        /* 16000 / 32768 and 2000000 / 32768, rounded to the nearest */
        out->milli_g[i] = (int16_t)((word(in + 2 * i) * 125 + 128) >> 8);
        out->milli_dps[i] = (word(in + 6 + 2 * i) * 15625 + 128) >> 8;
    }
    return HAL_OK;
}
