#include "ht16k33_drv.h"

enum { KEYS = 0x40, STANDBY = 0x20, RUN = 0x21, SHOW = 0x81, ROWS = 0xa0, CALLS = 0xa1, DIMMING = 0xe0 };

static int command(hal_i2c bus, uint8_t address, uint8_t what) {
    return hal_i2c_write(bus, address, &what, 1);
}

int ht16k33_start(hal_i2c bus, uint8_t address, bool calls) {
    static const uint8_t dark[8];
    int e = command(bus, address, RUN);
    if (!e)
        e = ht16k33_show(bus, address, 0, dark, 8);
    if (!e)
        e = command(bus, address, calls ? CALLS : ROWS);
    if (!e)
        e = command(bus, address, DIMMING);
    return e ? e : command(bus, address, SHOW);
}

int ht16k33_show(hal_i2c bus, uint8_t address, int first, const uint8_t *segments, int n) {
    uint8_t out[17];
    if (first < 0 || n < 0 || first + n > 8)
        return HAL_ERANGE;
    out[0] = (uint8_t)(2 * first);
    for (int i = 0; i < n; i++) {
        out[1 + 2 * i] = segments[i];
        out[2 + 2 * i] = 0; /* ROW8 to ROW15 are not on this package */
    }
    return hal_i2c_write(bus, address, out, 1 + 2 * (size_t)n);
}

int ht16k33_brightness(hal_i2c bus, uint8_t address, int level) {
    if (level < 0 || level > 15)
        return HAL_ERANGE;
    return command(bus, address, (uint8_t)(DIMMING | level));
}

int ht16k33_keys(hal_i2c bus, uint8_t address, uint32_t *keys) {
    /* All six at once: that is what clears them in the chip. */
    static const uint8_t from = KEYS;
    uint8_t in[6];
    int e = hal_i2c_write_read(bus, address, &from, 1, in, sizeof in);
    if (e)
        return e;
    *keys = in[0] | (uint32_t)in[2] << 8 | (uint32_t)in[4] << 16;
    return 0;
}

int ht16k33_sleep(hal_i2c bus, uint8_t address) {
    return command(bus, address, STANDBY);
}
