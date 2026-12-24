#include "bmp388_drv.h"

enum { ID = 0x00, STATUS = 0x03, DATA = 0x04, PWR_CTRL = 0x1b, OSR = 0x1c, TRIM = 0x31 };
enum { EIGHT_AND_ONE = 0x03, ONCE_BOTH = 0x13, MODE = 0x30, READY = 0x60 };

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *b, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, b, n);
}

/* The trimming by the addresses of table 23. */
static int64_t byte(const uint8_t *trim, int at) {
    return (int8_t)trim[at - TRIM];
}
static int64_t plain(const uint8_t *trim, int at) {
    return trim[at - TRIM] | trim[at + 1 - TRIM] << 8;
}
static int64_t word(const uint8_t *trim, int at) {
    return (int16_t)plain(trim, at);
}

/* In 1/65536 of a degree. */
static int64_t temperature(const uint8_t *trim, int64_t counts) {
    int64_t d = counts - plain(trim, 0x31) * 256;
    return ((d * plain(trim, 0x33)) >> 14) + ((d * d * byte(trim, 0x35)) >> 32);
}

/* In 1/256 of a pascal: the formula of appendix 9.3 with the powers of two of 9.1 taken out, so that
 * everything fits 64 bits for any trimming and temperatures up to 128 degrees. */
static int64_t pressure(const uint8_t *trim, int64_t counts, int64_t t) {
    int64_t t2 = t * t, cube = (t >> 8) * (t >> 8) * (t >> 8);
    int64_t offset = plain(trim, 0x3c) * 2048 + ((plain(trim, 0x3e) * t) >> 14) + ((byte(trim, 0x40) * t2) >> 32) +
                     ((byte(trim, 0x41) * cube) >> 31);
    /* 2^-36 */
    int64_t slope = (word(trim, 0x36) - 16384) * 65536 + (((word(trim, 0x38) - 16384) * t) >> 9) +
                    ((byte(trim, 0x3a) * t2) >> 28) + ((byte(trim, 0x3b) * cube) >> 25);
    /* 2^-56 */
    int64_t bend = word(trim, 0x42) * 256 + ((byte(trim, 0x44) * t) >> 8);
    int64_t square = counts * counts >> 16;
    return offset + ((counts * slope) >> 28) + ((square * bend) >> 32) +
           ((square * (counts >> 8) * byte(trim, 0x45)) >> 33);
}

int bmp388_read(hal_i2c bus, uint8_t address, bmp388_air *air) {
    static const uint8_t samples[] = {OSR, EIGHT_AND_ONE}, start[] = {PWR_CTRL, ONCE_BOTH};
    uint8_t id, mode, status, trim[21], raw[6];
    int e = get(bus, address, ID, &id, 1);
    if (e) { /* a bus that was held since a reset is free now, and the sensor has started */
        hal_sleep_ms(4);
        e = get(bus, address, ID, &id, 1);
    }
    if (e)
        return e;
    if (id != 0x50)
        return HAL_EDATA;
    e = get(bus, address, TRIM, trim, sizeof trim);
    /* A measurement that a reset of this processor has interrupted goes on to its end. */
    for (int tries = 0; !e; tries++) {
        e = get(bus, address, PWR_CTRL, &mode, 1);
        if (!e && !(mode & MODE))
            break;
        if (tries == 10)
            e = HAL_EDATA;
        hal_sleep_ms(4);
    }
    if (!e)
        e = get(bus, address, DATA, raw, sizeof raw); /* what was ready is no more */
    if (!e)
        e = hal_i2c_write(bus, address, samples, sizeof samples);
    if (!e)
        e = hal_i2c_write(bus, address, start, sizeof start);
    if (e)
        return e;
    hal_sleep_ms(22); /* 21.53 ms at the longest, table 22 */
    for (int tries = 0;; tries++) {
        e = get(bus, address, STATUS, &status, 1);
        if (e)
            return e;
        if ((status & READY) == READY)
            break;
        if (tries == 4)
            return HAL_EDATA;
        hal_sleep_ms(3);
    }
    e = get(bus, address, DATA, raw, sizeof raw);
    if (e)
        return e;
    int32_t up = raw[0] | raw[1] << 8 | (int32_t)raw[2] << 16, ut = raw[3] | raw[4] << 8 | (int32_t)raw[5] << 16;
    int64_t t = temperature(trim, ut);
    if (t < -128 * 65536 || t > 128 * 65536)
        return HAL_EDATA; /* counts or trimming that a disturbed bus has brought */
    int64_t pascals = pressure(trim, up, t);
    if (pascals <= 0 || pascals > 200000 * 256)
        return HAL_EDATA;
    air->milli_celsius = (int32_t)(t * 1000 >> 16);
    air->centi_pascals = (uint32_t)(pascals * 100 >> 8);
    return HAL_OK;
}
