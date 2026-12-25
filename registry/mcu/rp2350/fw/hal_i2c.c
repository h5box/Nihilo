/* hal_i2c.c - I2C by software, after UM10204, on the pins of the units (DS 12.2) but without them. A unit cannot send
 * an address without data, which is how one asks who is there, and has no way to free a bus on which a target
 * still holds SDA. The core stays with a transfer in either case; interrupts only stretch the clock.
 *
 * SDA moves SDA_HOLD after SCL has fallen. `low` is the time from there to the rise of SCL, `high` the time for which
 * SCL has then been seen up; both in cycles. */
#include "rp2350.h"

#define AT_LEAST_NS(ns) (((ns) * PER_US + 999) / 1000)
#define SDA_HOLD AT_LEAST_NS(400) /* SCL itself takes time to fall, and displays need 300 ns */
enum { STRETCH_US = 5000 };

static struct {
    uint32_t low, high;
} speeds[2];

static uint32_t cycles(void) {
    return io_get(DWT_CYCCNT);
}
static void pause(uint32_t since, uint32_t n) {
    while (cycles() - since < n) {
    }
}

/* Waits until SCL is up, which a target may delay. */
static int scl_rises(hal_i2c bus) {
    for (uint32_t since = cycles(); !hal_pin_read(bus.scl);)
        if (cycles() - since > STRETCH_US * PER_US)
            return HAL_ETIMEOUT;
    return HAL_OK;
}

/* Nine clocks, from SCL low to SCL low: sends the lowest nine bits of `word` and returns what was on SDA. */
static int shift(hal_i2c bus, uint32_t word) {
    uint32_t fell = cycles(), seen = 0;
    for (int bit = 8; bit >= 0; bit--) {
        pause(fell, SDA_HOLD);
        hal_pin_write(bus.sda, word >> bit & 1);
        pause(cycles(), speeds[bus.unit].low);
        hal_pin_write(bus.scl, true);
        if (scl_rises(bus))
            return HAL_ETIMEOUT;
        pause(cycles(), speeds[bus.unit].high);
        seen = seen << 1 | hal_pin_read(bus.sda);
        hal_pin_write(bus.scl, false);
        fell = cycles();
    }
    return (int)seen;
}

static int put(hal_i2c bus, uint8_t byte) {
    int seen = shift(bus, byte << 1 | 1);
    if (seen >= 0 && seen >> 1 != byte)
        return HAL_EBUS;
    return seen < 0 ? seen : seen & 1 ? HAL_ENACK : HAL_OK;
}

static int take(hal_i2c bus, bool last) {
    int seen = shift(bus, 0x1fe | last);
    if (seen >= 0 && (seen & 1) != last)
        return HAL_EBUS;
    return seen < 0 ? seen : seen >> 1;
}

/* A target in the middle of a byte may hold SDA low against the STOP. It lets go for an acknowledge, at the latest at
 * the ninth clock, and then the STOP gets through. */
static int stop(hal_i2c bus) {
    for (int clock = 0; clock < 9; clock++) {
        hal_pin_write(bus.scl, false);
        pause(cycles(), SDA_HOLD);
        hal_pin_write(bus.sda, false);
        pause(cycles(), speeds[bus.unit].low);
        hal_pin_write(bus.scl, true);
        int e = scl_rises(bus);
        pause(cycles(), speeds[bus.unit].high);
        hal_pin_write(bus.sda, true);
        if (e)
            return e;
        pause(cycles(), SDA_HOLD + speeds[bus.unit].low); /* free for a whole low phase before the next START */
        if (hal_pin_read(bus.sda))
            return HAL_OK;
    }
    return HAL_EBUS;
}

/* START and the address. Somebody may still hold a line, for example because the last transfer ended with a reset of
 * this chip. */
static int start(hal_i2c bus, uint32_t address) {
    int e = scl_rises(bus);
    if (!e && !hal_pin_read(bus.sda))
        e = stop(bus);
    if (e)
        return e;
    pause(cycles(), SDA_HOLD + speeds[bus.unit].low);
    hal_pin_write(bus.sda, false);
    pause(cycles(), speeds[bus.unit].high);
    hal_pin_write(bus.scl, false);
    return put(bus, (uint8_t)address);
}

/* What went wrong first counts, but a clock that is stuck explains everything else. */
static int end(hal_i2c bus, int e) {
    int stopped = e == HAL_ETIMEOUT ? e : stop(bus);
    hal_pin_write(bus.sda, true); /* in every case nothing is held any more */
    hal_pin_write(bus.scl, true);
    return e && stopped != HAL_ETIMEOUT ? e : stopped;
}

void hal_i2c_init(hal_i2c bus, uint32_t hertz) {
    hertz = hertz > 400000 ? 400000 : hertz < 1000 ? 1000 : hertz;
    /* UM10204 table 10 wants SCL low for 1.3 us at least, or for 4.7 up to 100 kHz, where half a period is more. It
     * wants SCL high for 0.6 or 4 us, counted from 70 % of the supply. A wire that rises as slowly as allowed gets
     * there up to 0.34 or 1.14 us after the pin has seen it high. */
    uint32_t period = HERTZ / hertz + 1, low = period / 2;
    uint32_t high = hertz > 100000 ? AT_LEAST_NS(600 + 340) : AT_LEAST_NS(4000 + 1140);
    if (low < AT_LEAST_NS(1300))
        low = AT_LEAST_NS(1300);
    if (high < period - low)
        high = period - low;
    speeds[bus.unit].low = low - SDA_HOLD;
    speeds[bus.unit].high = high;
    hal_pin_mode(bus.sda, HAL_OUT_OPEN_DRAIN);
    hal_pin_mode(bus.scl, HAL_OUT_OPEN_DRAIN);
    hal_pin_write(bus.sda, true);
    hal_pin_write(bus.scl, true);
}

int hal_i2c_write(hal_i2c bus, uint8_t address, const uint8_t *data, size_t n) {
    int e = start(bus, address << 1);
    while (!e && n--)
        e = put(bus, *data++);
    return end(bus, e);
}

int hal_i2c_read(hal_i2c bus, uint8_t address, uint8_t *data, size_t n) {
    int e = start(bus, address << 1 | 1);
    while (!e && n--) {
        int byte = take(bus, n == 0);
        if (byte < 0)
            e = byte;
        else
            *data++ = (uint8_t)byte;
    }
    return end(bus, e);
}

int hal_i2c_write_read(hal_i2c bus, uint8_t address, const uint8_t *out, size_t n, uint8_t *in, size_t m) {
    int e = start(bus, address << 1);
    while (!e && n--)
        e = put(bus, *out++);
    if (e)
        return end(bus, e);
    /* Another START needs both lines up. This chip has let go of SDA for the last acknowledge, and hal_i2c_read()
     * waits for SCL. */
    pause(cycles(), SDA_HOLD + speeds[bus.unit].low);
    if (!hal_pin_read(bus.sda))
        return end(bus, HAL_EBUS);
    hal_pin_write(bus.scl, true);
    return hal_i2c_read(bus, address, in, m);
}
