#include "ltr303_drv.h"

enum { CONTROL = 0x80, RATE = 0x85, PART_ID = 0x86, DATA = 0x88 };
enum { ACTIVE = 0x01, GAIN_1 = 0x00, GAIN_96 = 0x1c };
enum { EVERY_100_MS = 0x01 }; /* each of 100 ms */

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *b, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, b, n);
}
static int put(hal_i2c bus, uint8_t address, uint8_t reg, unsigned value) {
    uint8_t b[] = {reg, (uint8_t)value};
    return hal_i2c_write(bus, address, b, sizeof b);
}

/* Channel 0 sees light and infrared, channel 1 infrared alone. */
static int measure(hal_i2c bus, uint8_t address, unsigned gain, uint32_t channel[2]) {
    uint8_t b[5];
    int e = put(bus, address, CONTROL, gain);
    if (!e) /* what an interrupted reading has left does not count as new */
        e = get(bus, address, DATA, b, 4);
    if (!e)
        e = put(bus, address, CONTROL, gain | ACTIVE);
    if (e)
        return e;
    hal_sleep_ms(111);
    for (int tries = 0;; tries++) {
        /* The status first: it stands behind the data, and reading those makes them old. */
        e = get(bus, address, DATA + 4, b + 4, 1);
        if (e)
            return e;
        if ((b[4] & 0xf4) == (0x04 | gain << 2)) /* valid, with this gain, and new */
            break;
        if (tries == 10)
            return HAL_EDATA;
        hal_sleep_ms(3);
    }
    e = get(bus, address, DATA, b, 4);
    if (e)
        return e;
    channel[1] = b[0] | (uint32_t)b[1] << 8;
    channel[0] = b[2] | (uint32_t)b[3] << 8;
    return HAL_OK;
}

/* Lite-On's formula of its "Appendix A", in ten-thousandths: at gain 1 and 100 ms. */
static uint32_t light(const uint32_t channel[2]) {
    uint32_t both = channel[0] + channel[1], share = both ? channel[1] * 100 / both : 0;
    if (share < 45)
        return 17743 * channel[0] + 11059 * channel[1];
    if (share < 64)
        return 42785 * channel[0] - 19548 * channel[1];
    if (share < 85)
        return 5926 * channel[0] + 1185 * channel[1];
    return 0;
}

int ltr303_read(hal_i2c bus, uint8_t address, uint32_t *milli_lux) {
    uint32_t channel[2], lux = 0;
    uint8_t id;
    int e = get(bus, address, PART_ID, &id, 1);
    if (e) /* a bus that was held since a reset is free now */
        e = get(bus, address, PART_ID, &id, 1);
    if (e)
        return e;
    if (id >> 4 != 0x0a)
        return HAL_EDATA;
    /* It may just have got its supply. Until it listens go 100 ms, and with an LTR-329 up to 1 s. */
    uint8_t rate = 0;
    for (int tries = 0; tries < 60; tries++) {
        e = put(bus, address, RATE, EVERY_100_MS);
        if (!e)
            e = get(bus, address, RATE, &rate, 1);
        if (e || rate == EVERY_100_MS)
            break;
        hal_sleep_ms(20);
    }
    if (!e && rate != EVERY_100_MS)
        e = HAL_EDATA;
    if (!e)
        e = measure(bus, address, GAIN_1, channel);
    if (!e) {
        lux = light(channel) / 10;
        if (channel[0] < 200 && channel[1] < 200) {
            e = measure(bus, address, GAIN_96, channel);
            lux = light(channel) / 960;
        }
    }
    int off = put(bus, address, CONTROL, 0);
    if (e || off)
        return e ? e : off;
    *milli_lux = lux;
    return HAL_OK;
}
