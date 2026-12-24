#include "tmp117_drv.h"

enum { RESULT = 0x00, CONFIG = 0x01, DEVICE_ID = 0x0f };
enum { ONCE_OF_EIGHT = 0x0c20, DATA_READY = 0x2000 };

static int read_register(hal_i2c bus, uint8_t address, uint8_t reg, uint16_t *value) {
    uint8_t b[2];
    int e = hal_i2c_write_read(bus, address, &reg, 1, b, 2);
    if (!e)
        *value = (uint16_t)(b[0] << 8 | b[1]);
    return e;
}

int tmp117_read(hal_i2c bus, uint8_t address, int32_t *milli_celsius) {
    static const uint8_t start[] = {CONFIG, ONCE_OF_EIGHT >> 8, ONCE_OF_EIGHT & 0xff};
    uint16_t id, config, result;
    int e = read_register(bus, address, DEVICE_ID, &id);
    if (e) /* a bus that was held since a reset is free now */
        e = read_register(bus, address, DEVICE_ID, &id);
    if (e)
        return e;
    if ((id & 0xfff) != 0x117)
        return HAL_EDATA;
    /* It ignores what is written in its first 1.5 ms. */
    hal_sleep_ms(3);
    e = hal_i2c_write(bus, address, start, sizeof start);
    if (e)
        return e;
    /* Eight times 17.5 ms at the longest, by a clock that may be a few percent off. */
    hal_sleep_ms(141);
    for (int tries = 0;; tries++) {
        e = read_register(bus, address, CONFIG, &config);
        if (e)
            return e;
        if (config & DATA_READY)
            break;
        if (tries == 7)
            return HAL_EDATA;
        hal_sleep_ms(2);
    }
    e = read_register(bus, address, RESULT, &result);
    if (e)
        return e;
    *milli_celsius = (int16_t)result * 125 / 16; /* one is 1/128 of a degree */
    return HAL_OK;
}
