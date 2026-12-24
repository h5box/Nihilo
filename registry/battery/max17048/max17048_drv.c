#include "max17048_drv.h"

enum { VCELL = 0x02, VERSION = 0x08, CONFIG = 0x0c, VALRT = 0x14, CRATE = 0x16, STATUS = 0x1a };
enum { RCOMP = 0x9700, ALERT = 0x0020 };
enum { IS_LOW = 0x1000, UNDER = 0x0400, OVER = 0x0200, FRESH = 0x0100 };

static int get(hal_i2c bus, uint8_t address, uint8_t at, uint16_t *value) {
    uint8_t b[2];
    int e = hal_i2c_write_read(bus, address, &at, 1, b, sizeof b);
    if (!e)
        *value = (uint16_t)(b[0] << 8 | b[1]);
    return e;
}

static int set(hal_i2c bus, uint8_t address, uint8_t at, uint16_t value) {
    const uint8_t b[] = {at, (uint8_t)(value >> 8), (uint8_t)value};
    return hal_i2c_write(bus, address, b, sizeof b);
}

int max17048_setup(hal_i2c bus, uint8_t address, const max17048_limits *limits) {
    uint16_t version;
    if (limits->low_percent < 1 || limits->low_percent > 32 || limits->least_mv > 5100 || limits->most_mv > 5100)
        return HAL_ERANGE;
    int e = get(bus, address, VERSION, &version);
    if (!e && (version & 0xfff0) != 0x0010)
        e = HAL_EDATA;
    if (!e)
        e = set(bus, address, VALRT, (uint16_t)(limits->least_mv / 20 << 8 | limits->most_mv / 20));
    if (!e)
        e = set(bus, address, CONFIG, (uint16_t)(RCOMP | (32 - limits->low_percent)));
    return e ? e : set(bus, address, STATUS, 0);
}

int max17048_read(hal_i2c bus, uint8_t address, max17048_reading *out) {
    uint16_t volts, rate, status;
    int e = get(bus, address, VCELL, &volts);
    if (!e)
        e = get(bus, address, VCELL + 2, &out->percent_256);
    if (!e)
        e = get(bus, address, CRATE, &rate);
    if (!e)
        e = get(bus, address, STATUS, &status);
    if (e)
        return e;
    /* 78.125 uV and 0.208 percent an hour. */
    out->millivolts = (uint16_t)((uint32_t)volts * 5 / 64);
    out->rate = (int32_t)(int16_t)rate * 208;
    out->fresh = status & FRESH;
    return HAL_OK;
}

int max17048_alert(hal_i2c bus, uint8_t address, unsigned *why) {
    uint16_t status, config;
    int e = get(bus, address, STATUS, &status);
    if (!e)
        e = get(bus, address, CONFIG, &config);
    if (!e)
        e = set(bus, address, STATUS, (uint16_t)(status & FRESH));
    if (!e)
        e = set(bus, address, CONFIG, (uint16_t)(config & ~ALERT));
    if (!e)
        *why = (status & IS_LOW ? MAX17048_LOW : 0) | (status & UNDER ? MAX17048_UNDER : 0) |
               (status & OVER ? MAX17048_OVER : 0);
    return e;
}
