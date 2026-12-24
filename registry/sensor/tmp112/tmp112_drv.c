#include "tmp112_drv.h"

enum { RESULT = 0x00, CONFIG = 0x01 };
enum {
    READY = 0x8000,
    SHUTDOWN = 0x0100,
    REST = 0x60a0, /* of the bits that nobody changes: 12 bits, 4 per second */
    ALWAYS = 0x600f,
    ALWAYS_IS = 0x6000, /* it has no register that says who it is */
};

static int read_register(hal_i2c bus, uint8_t address, uint8_t reg, uint16_t *value) {
    uint8_t b[2];
    int e = hal_i2c_write_read(bus, address, &reg, 1, b, 2);
    if (!e)
        *value = (uint16_t)(b[0] << 8 | b[1]);
    return e;
}

static int configure(hal_i2c bus, uint8_t address, unsigned value) {
    uint8_t b[] = {CONFIG, (uint8_t)(value >> 8), (uint8_t)value};
    return hal_i2c_write(bus, address, b, sizeof b);
}

int tmp112_read(hal_i2c bus, uint8_t address, int32_t *milli_celsius) {
    uint16_t config, result;
    int e = read_register(bus, address, CONFIG, &config);
    if (e) /* a bus that was held since a reset is free now */
        e = read_register(bus, address, CONFIG, &config);
    if (e)
        return e;
    if ((config & ALWAYS) != ALWAYS_IS)
        return HAL_EDATA;
    if (!(config & SHUTDOWN)) {
        /* It converts on its own, and finishes that first: 35 ms at most in those that were
         * made after the datasheet of 2009, 15 ms in later ones. */
        e = configure(bus, address, REST | SHUTDOWN);
        if (e)
            return e;
        hal_sleep_ms(40);
    }
    e = configure(bus, address, REST | SHUTDOWN | READY);
    if (e)
        return e;
    hal_sleep_ms(12);
    for (int tries = 0;; tries++) {
        e = read_register(bus, address, CONFIG, &config);
        if (e)
            return e;
        if (config & READY)
            break;
        if (tries == 10)
            return HAL_EDATA;
        hal_sleep_ms(4); /* which may be 1 ms less */
    }
    e = read_register(bus, address, RESULT, &result);
    if (e)
        return e;
    *milli_celsius = (int16_t)result * 125 / 32; /* one is 1/256 of a degree */
    return HAL_OK;
}
