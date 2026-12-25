#include "bmp581_drv.h"

enum { ID = 0x01, INT_SOURCE = 0x15, DATA = 0x1d, INT_STATUS = 0x27, OSR = 0x36, ODR = 0x37 };
enum { BOTH_16 = 0x60, ONE_HERTZ = 0x70, FORCED = 0x02, MODE = 0x03, READY = 0x01 };

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *b, size_t n) {
    return hal_i2c_write_read(bus, address, &reg, 1, b, n);
}

int bmp581_read(hal_i2c bus, uint8_t address, bmp581_air *air) {
    /* Two writes: a new oversampling holds from the next measurement on. */
    static const uint8_t source[] = {INT_SOURCE, READY}; /* else INT_STATUS never says that data are there */
    static const uint8_t samples[] = {OSR, BOTH_16}, start[] = {ODR, ONE_HERTZ | FORCED};
    uint8_t id, mode, status, raw[6];
    int e = get(bus, address, ID, &id, 1);
    if (e) { /* a bus that was held since a reset is free now, and the sensor has started */
        hal_sleep_ms(4);
        e = get(bus, address, ID, &id, 1);
    }
    if (e)
        return e;
    if (id != 0x50)
        return HAL_EDATA;
    /* A measurement that a reset of this processor has interrupted goes on to its end. */
    for (int tries = 0;; tries++) {
        e = get(bus, address, ODR, &mode, 1);
        if (e)
            return e;
        if (!(mode & MODE))
            break;
        if (tries == 10)
            return HAL_EDATA;
        hal_sleep_ms(3);
    }
    e = hal_i2c_write(bus, address, samples, sizeof samples);
    if (!e)
        e = hal_i2c_write(bus, address, source, sizeof source);
    if (!e)
        e = get(bus, address, INT_STATUS, &status, 1); /* which forgets what was ready */
    if (!e)
        e = hal_i2c_write(bus, address, start, sizeof start);
    if (e)
        return e;
    hal_sleep_ms(16); /* 4 ms to wake up, 1 and 10.4 ms with 5 % more to measure */
    for (int tries = 0;; tries++) {
        e = get(bus, address, INT_STATUS, &status, 1);
        if (e)
            return e;
        if (status & READY)
            break;
        if (tries == 4)
            return HAL_EDATA;
        hal_sleep_ms(3);
    }
    e = get(bus, address, DATA, raw, sizeof raw);
    if (e)
        return e;
    int32_t t = raw[0] | raw[1] << 8 | (int32_t)(int8_t)raw[2] * 65536;
    uint32_t p = (uint32_t)raw[3] | (uint32_t)raw[4] << 8 | (uint32_t)raw[5] << 16;
    if (t == 0x7f7f7f || p == 0x7f7f7f)
        return HAL_EDATA; /* it has not measured, for its supply was gone meanwhile */
    air->milli_celsius = (int32_t)((int64_t)t * 1000 >> 16);
    air->centi_pascals = p * 25 / 16;
    return HAL_OK;
}
