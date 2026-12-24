#include "bh1750_drv.h"

enum { ONCE_FINE = 0x20, NORMAL = 69, SHORTEST = 31 };

static int tell(hal_i2c bus, uint8_t address, unsigned command) {
    uint8_t byte = (uint8_t)command;
    int e = hal_i2c_write(bus, address, &byte, 1);
    if (e) /* a bus that was held since a reset is free now */
        e = hal_i2c_write(bus, address, &byte, 1);
    return e;
}

/* One measurement that takes `times` / 69 of the normal time. */
static int measure(hal_i2c bus, uint8_t address, unsigned times, uint32_t *counts) {
    uint8_t b[2];
    int e = tell(bus, address, 0x40 | times >> 5);
    if (!e)
        e = tell(bus, address, 0x60 | (times & 0x1f));
    if (!e)
        e = tell(bus, address, ONCE_FINE);
    if (e)
        return e;
    /* 180 ms at most; the first of these may be short, and the clock 5 % fast. */
    hal_sleep_ms(191 * times / NORMAL + 2);
    e = hal_i2c_read(bus, address, b, 2);
    *counts = (uint32_t)b[0] << 8 | b[1];
    return e;
}

int bh1750_read(hal_i2c bus, uint8_t address, uint32_t *milli_lux) {
    uint32_t counts, each = 100000 / 12; /* 1 / 1.2 lx, in ten-thousandths */
    int e = measure(bus, address, NORMAL, &counts);
    if (!e && counts == 0xffff) {
        e = measure(bus, address, SHORTEST, &counts);
        each = each * NORMAL / SHORTEST;
    }
    if (e)
        return e;
    *milli_lux = counts * each / 10;
    return HAL_OK;
}
