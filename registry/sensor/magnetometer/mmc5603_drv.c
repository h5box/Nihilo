#include "mmc5603_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, in, n);
}

int mmc5603_start(hal_i2c bus, uint8_t address) {
    uint8_t id;
    hal_sleep_ms(7); /* 5 ms; a sleep may be a little short */
    int e = get(bus, address, 0x39, &id, 1);
    if (!e && id != 0x10)
        e = HAL_EDATA;
    if (!e)
        e = set(bus, address, 0x1c, 0x80);
    if (!e)
        hal_sleep_ms(23); /* 20 ms after a reset */
    return e;
}

int mmc5603_read(hal_i2c bus, uint8_t address, field_sample *out) {
    uint8_t in[9], status = 0;
    /* one measurement, set and reset around it */
    int e = set(bus, address, 0x1b, 0x21);
    /* 6.6 ms each way; the datasheet wants the status read until the measurement is done */
    hal_sleep_ms(15);
    for (int i = 0; !e && !(status & 0x40) && i < 6; i++) {
        if (i)
            hal_sleep_ms(2);
        e = get(bus, address, 0x18, &status, 1);
    }
    if (!e && !(status & 0x40))
        e = HAL_ETIMEOUT;
    if (!e)
        e = get(bus, address, 0x00, in, sizeof in);
    for (int i = 0; !e && i < 3; i++) {
        int32_t count = (int32_t)((uint32_t)in[2 * i] << 12 | (uint32_t)in[2 * i + 1] << 4 | in[6 + i] >> 4);
        /* 16384 counts are 100 000 nT */
        out->nanotesla[i] = (count - 524288) * 3125 / 512;
    }
    return e;
}
