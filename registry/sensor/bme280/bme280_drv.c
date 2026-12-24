#include "bme280_drv.h"

enum {
    TRIM = 0x88,
    TRIM_H1 = 0xa1,
    ID = 0xd0,
    TRIM_H2 = 0xe1,
    CTRL_HUM = 0xf2,
    STATUS = 0xf3,
    CTRL_MEAS = 0xf4,
    CONFIG = 0xf5,
    DATA = 0xf7
};
enum { ONCE_EACH = 0x24, FORCED = 0x01, MEASURING = 0x08 };

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *b, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, b, n);
}

/* What the trimming words 1, 2, 3.. are, the first of which has no sign. */
static int32_t word(const uint8_t *b, int number) {
    uint16_t raw = (uint16_t)(b[2 * number - 2] | b[2 * number - 1] << 8);
    return number == 1 ? raw : (int16_t)raw;
}

/* In 1/5120 of a degree, from which the other two start. */
static int32_t fine(const uint8_t *trim, int32_t counts) {
    int32_t t1 = word(trim, 1), near = (counts >> 4) - t1;
    /* 64 bits: wild numbers that come with a disturbed bus must not overflow */
    int32_t a = (int32_t)(((int64_t)((counts >> 3) - t1 * 2) * word(trim, 2)) >> 11);
    return a + (int32_t)((((int64_t)near * near) >> 12) * word(trim, 3) >> 14);
}

/* Pascal in 1/256, 0 if there is no such pressure. The formula is that of section 4.2.3,
 * with products of powers of two where Bosch shifts numbers that may be negative. */
static uint32_t pressure(const uint8_t *d, int32_t counts, int32_t t_fine) {
    int64_t t = (int64_t)t_fine - 128000;
    int64_t b = t * t * word(d, 6) + t * word(d, 5) * 131072 + (int64_t)word(d, 4) * 34359738368;
    int64_t a = ((t * t * word(d, 3)) >> 8) + t * word(d, 2) * 4096;
    a = ((((int64_t)1 << 47) + a) >> 16) * word(d, 1) >> 17;
    if (a <= 0)
        return 0;
    int64_t n = (1048576 - (int64_t)counts) * 2147483648 - b;
    if (n < 0 || n > INT64_MAX / 3125)
        return 0;
    int64_t x = n * 3125 / a;
    if (x >> 34) /* above 2600 hPa: trimming that a disturbed bus has brought */
        return 0;
    a = (word(d, 9) * (x >> 13) * (x >> 13)) >> 25;
    b = (word(d, 8) * x) >> 19;
    x = ((x + a + b) >> 8) + (int64_t)word(d, 7) * 16;
    return x > 0 ? (uint32_t)x : 0;
}

/* Percent in 1/1024. */
static uint32_t humidity(uint8_t h1, const uint8_t *h, int32_t counts, int32_t t_fine) {
    int64_t h2 = (int16_t)(h[0] | h[1] << 8), h3 = h[2], h6 = (int8_t)h[6];
    int64_t h4 = (int8_t)h[3] * 16 + (h[4] & 15), h5 = (int8_t)h[5] * 16 + (h[4] >> 4);
    int64_t t = (int64_t)t_fine - 76800;
    int64_t a = ((int64_t)counts * 16384 - h4 * 1048576 - h5 * t + 16384) >> 15;
    int64_t b = (((((t * h6) >> 10) * (((t * h3) >> 11) + 32768)) >> 10) + 2097152) * h2;
    int64_t x = a * ((b + 8192) >> 14);
    x = x < 0 ? 0 : x > 1073741824 ? 1073741824 : x; /* so that its square has room */
    x -= ((((x >> 15) * (x >> 15)) >> 7) * h1) >> 4;
    x = x < 0 ? 0 : x > 419430400 ? 419430400 : x;
    return (uint32_t)(x >> 12);
}

int bme280_read(hal_i2c bus, uint8_t address, bme280_air *air) {
    /* The mode comes last: with it the measurement begins, and the humidity takes effect. */
    static const uint8_t start[] = {CONFIG, 0, CTRL_HUM, 1, CTRL_MEAS, ONCE_EACH | FORCED};
    uint8_t id, h1, status, trim[24], h[7], raw[8];
    int e = get(bus, address, ID, &id, 1);
    if (e) { /* a bus that was held since a reset is free now, and the sensor has started */
        hal_sleep_ms(4);
        e = get(bus, address, ID, &id, 1);
    }
    if (e)
        return e;
    if (id != 0x60)
        return HAL_EDATA;
    e = get(bus, address, TRIM, trim, sizeof trim);
    if (!e)
        e = get(bus, address, TRIM_H1, &h1, 1);
    if (!e)
        e = get(bus, address, TRIM_H2, h, sizeof h);
    /* A measurement that a reset has interrupted goes on, and nothing else is heard then. */
    for (int tries = 0; !e; tries++) {
        e = get(bus, address, STATUS, &status, 1);
        if (!e && !(status & MEASURING))
            break;
        if (tries == 10)
            e = HAL_EDATA;
        hal_sleep_ms(4);
    }
    if (!e)
        e = hal_i2c_write(bus, address, start, sizeof start);
    if (e)
        return e;
    hal_sleep_ms(11); /* 9.3 ms at the longest, says appendix 9.1 */
    for (int tries = 0;; tries++) {
        e = get(bus, address, STATUS, &status, 1);
        if (e)
            return e;
        if (!(status & MEASURING))
            break;
        if (tries == 4)
            return HAL_EDATA;
        hal_sleep_ms(3);
    }
    e = get(bus, address, DATA, raw, sizeof raw);
    if (e)
        return e;
    int32_t up = raw[0] << 12 | raw[1] << 4 | raw[2] >> 4, ut = raw[3] << 12 | raw[4] << 4 | raw[5] >> 4;
    int32_t t = fine(trim, ut);
    uint32_t pascals = pressure(trim + 6, up, t);
    if (ut == 0x80000 || up == 0x80000 || !pascals)
        return HAL_EDATA; /* it has not measured, for its supply was gone meanwhile */
    air->milli_celsius = (int32_t)((int64_t)t * 25 / 128);
    air->pascals = (pascals + 128) >> 8;
    air->milli_percent = (uint32_t)((uint64_t)humidity(h1, h, raw[6] << 8 | raw[7], t) * 1000 >> 10);
    return HAL_OK;
}
