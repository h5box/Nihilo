#include "veml7700_drv.h"

enum { CONFIG = 0x00, SAVING = 0x03, ALS = 0x04 };
enum { SHUTDOWN = 0x0001 };

static int configure(hal_i2c bus, uint8_t address, uint8_t reg, unsigned value) {
    uint8_t b[] = {reg, (uint8_t)value, (uint8_t)(value >> 8)};
    return hal_i2c_write(bus, address, b, sizeof b);
}

static int measure(hal_i2c bus, uint8_t address, unsigned config, uint32_t ms, uint32_t *counts) {
    static const uint8_t reg = ALS;
    uint8_t b[2];
    int e = configure(bus, address, CONFIG, config | SHUTDOWN);
    if (!e)
        e = configure(bus, address, CONFIG, config);
    if (e)
        return e;
    /* The integration may take 30 % longer, and the clock here be a few percent fast. */
    hal_sleep_ms(4 + ms * 14 / 10);
    e = hal_i2c_write_read(bus, address, &reg, 1, b, 2);
    if (!e)
        *counts = b[0] | (uint32_t)b[1] << 8;
    return e;
}

/* The polynomial of Vishay's application note 84323, for thousandths of a lux up to 36e6.
 * The coefficients are multiplied by 2^64, 2^64, 2^48 and 2^48; x has 8 bits after the point. */
static uint32_t corrected(uint32_t milli_lux) {
    int64_t x = (int64_t)milli_lux * 256 / 1000;
    int64_t y = 11093100 * x / 256 - 173259000000;
    y = y * x / 256 / 65536 + 22936917000;
    y = y * x / 256 + 282122360000000;
    y = y / 65536 * x / 256; /* lux, multiplied by 2^32 */
    return (uint32_t)(y / 4096 * 1000 / 1048576);
}

int veml7700_read(hal_i2c bus, uint8_t address, uint32_t *milli_lux) {
    /* Lux for a count: 0.5376 at gain 1/8, 0.0336 at gain 2, and 0.0042 there with 800 ms. */
    static const struct {
        uint16_t config, ms;
        uint32_t micro_lux;
    } STEPS[] = {{0x1000, 100, 537600}, {0x0800, 100, 33600}, {0x08c0, 800, 4200}};
    uint32_t counts = 0;
    int e = configure(bus, address, SAVING, 0);
    if (e) /* a bus that was held since a reset is free now */
        e = configure(bus, address, SAVING, 0);
    int step = 0;
    for (; !e; step++) {
        e = measure(bus, address, STEPS[step].config, STEPS[step].ms, &counts);
        if (counts > 100 || step == 2)
            break;
    }
    int off = configure(bus, address, CONFIG, SHUTDOWN);
    if (e || off)
        return e ? e : off;
    *milli_lux = corrected((uint32_t)((uint64_t)counts * STEPS[step].micro_lux / 1000));
    return HAL_OK;
}
