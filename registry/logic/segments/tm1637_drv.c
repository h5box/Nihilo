#include "tm1637_drv.h"

enum { WRITE = 0x40, READ = 0x42, CONTROL = 0x80, ON = 0x08, ADDRESS = 0xc0, GRIDS = 6 };

const uint8_t tm1637_digits[16] = {0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07,
                                   0x7f, 0x6f, 0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71};

/* Low, or left to the resistor. 5 us: the keys want less than 250 kHz, and 10 kohm lift 100 pF in 1.2 us. */
static void line(hal_pin pin, bool high) {
    if (high) {
        hal_pin_mode(pin, HAL_IN);
    } else {
        hal_pin_write(pin, false);
        hal_pin_mode(pin, HAL_OUT);
    }
    hal_delay_us(5);
}

static void begin(const tm1637 *d) {
    line(d->dio, false);
    line(d->clk, false);
}

static void end(const tm1637 *d) {
    line(d->dio, false);
    line(d->clk, true);
    line(d->dio, true);
}

static bool put(const tm1637 *d, uint8_t out) {
    for (int bit = 0; bit < 8; bit++) {
        line(d->dio, out >> bit & 1);
        line(d->clk, true);
        line(d->clk, false);
    }
    line(d->dio, true);
    line(d->clk, true);
    bool ok = !hal_pin_read(d->dio);
    line(d->clk, false);
    return ok;
}

static int command(const tm1637 *d, uint8_t what) {
    begin(d);
    bool ok = put(d, what);
    end(d);
    return ok ? 0 : HAL_ENACK;
}

int tm1637_start(const tm1637 *d) {
    static const uint8_t dark[GRIDS];
    line(d->clk, true);
    line(d->dio, true);
    int e = tm1637_show(d, 0, dark, GRIDS);
    return e ? e : tm1637_brightness(d, 0);
}

int tm1637_show(const tm1637 *d, int first, const uint8_t *segments, int n) {
    if (first < 0 || n < 0 || first + n > GRIDS)
        return HAL_ERANGE;
    int e = command(d, WRITE);
    if (e)
        return e;
    begin(d);
    bool ok = put(d, (uint8_t)(ADDRESS + first));
    for (int i = 0; ok && i < n; i++)
        ok = put(d, segments[i]);
    end(d);
    return ok ? 0 : HAL_ENACK;
}

int tm1637_brightness(const tm1637 *d, int level) {
    if (level < 0 || level > 8)
        return HAL_ERANGE;
    return command(d, level ? (uint8_t)(CONTROL | ON | (level - 1)) : CONTROL);
}

int tm1637_key(const tm1637 *d, int *key) {
    uint8_t in = 0;
    begin(d);
    bool ok = put(d, READ);
    for (int bit = 0; ok && bit < 8; bit++) {
        line(d->clk, true);
        in |= (uint8_t)(hal_pin_read(d->dio) << bit);
        line(d->clk, false);
    }
    line(d->clk, true); /* the ninth */
    line(d->clk, false);
    end(d);
    if (!ok)
        return HAL_ENACK;
    if (in == 0xff)
        *key = TM1637_NO_KEY;
    else if (in >> 5 == 7 && (in >> 3 & 3) % 3)
        *key = 7 - (in & 7) + (in & 8 ? 8 : 0);
    else
        return HAL_EDATA;
    return 0;
}
