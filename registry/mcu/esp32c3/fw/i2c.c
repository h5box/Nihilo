/* i2c.c - I2C by software, after UM10204. The controller of this chip takes its transfers as
 * lists of commands and has a state that can get stuck; a sequence that looks at the bus at
 * every step has none, and it needs no unit. Half a clock is far shorter than waking up, so the
 * core stays with a transfer. Interrupts only stretch the clock.
 *
 * SDA moves SDA_HOLD after SCL has fallen. `low` is the time from there to the rise of SCL, `high`
 * the time for which SCL has then been seen up; both in cycles. */
#include "hal.h"
#include "irq.h"

#define AT_LEAST_NS(ns) (((ns) * 80u + 999) / 1000)
#define PER_US 80u

static struct {
    uint32_t low, high;
} i2c;
#define SDA_HOLD AT_LEAST_NS(400) /* SCL itself takes time to fall, and displays need 300 ns */
#define AROUND 40                 /* cycles that a clock takes in addition to its phases, or more */
#define STRETCH_US 5000u

static inline void pause(uint32_t since, uint32_t cycles) {
    while (cycles_now() - since < cycles) {
    }
}

/* The cycles stand still while the core sleeps, so another clock counts here. */
static int scl_rises_late(hal_i2c bus) {
    for (uint32_t since = hal_micros(); !hal_pin_read(bus.scl); hal_idle())
        if (hal_micros() - since > STRETCH_US)
            return HAL_ETIMEOUT;
    return HAL_OK;
}

/* Waits until SCL is up, which a target may delay. */
static int scl_rises(hal_i2c bus) {
    for (uint32_t since = cycles_now(); !hal_pin_read(bus.scl);)
        if (cycles_now() - since > 50 * PER_US)
            return scl_rises_late(bus);
    return HAL_OK;
}

/* Nine clocks, from SCL low to SCL low: sends the lowest nine bits of `word` and returns what
 * was on SDA. */
static int i2c_shift(hal_i2c bus, uint32_t word) {
    const uint32_t scl = BIT(bus.scl), sda = BIT(bus.sda);
    const uint32_t low = i2c.low, high = i2c.high;
    uint32_t fell = cycles_now();
    word |= 1u << 22; /* nine shifts take this mark to the top */
    do {
        pause(fell, SDA_HOLD);
        if (word & 0x100)
            GPIO_OUT_W1TS = sda;
        else
            GPIO_OUT_W1TC = sda;
        pause(cycles_now(), low);
        GPIO_OUT_W1TS = scl;
        for (uint32_t since = cycles_now(); !(GPIO_IN & scl);)
            if (__builtin_expect(cycles_now() - since > 2 * PER_US, 0) && scl_rises(bus))
                return HAL_ETIMEOUT;
        pause(cycles_now(), high);
        uint32_t seen = GPIO_IN;
        GPIO_OUT_W1TC = scl;
        fell = cycles_now();
        word = word << 1 | ((seen & sda) != 0);
    } while (!(word >> 31));
    return word & 0x1ff;
}

static int i2c_put(hal_i2c bus, uint8_t byte) {
    int seen = i2c_shift(bus, byte << 1 | 1);
    if (seen >= 0 && seen >> 1 != byte)
        return HAL_EBUS;
    return seen < 0 ? seen : seen & 1 ? HAL_ENACK : HAL_OK;
}

static int i2c_get(hal_i2c bus, bool last) {
    int seen = i2c_shift(bus, 0x1fe | last);
    if (seen >= 0 && (seen & 1) != last)
        return HAL_EBUS;
    return seen < 0 ? seen : seen >> 1;
}

/* A target in the middle of a byte may hold SDA low against the STOP. It lets go for an
 * acknowledge, at the latest at the ninth clock, and then the STOP gets through. */
static int i2c_stop(hal_i2c bus) {
    for (int clock = 0; clock < 9; clock++) {
        hal_pin_write(bus.scl, false);
        pause(cycles_now(), SDA_HOLD);
        hal_pin_write(bus.sda, false);
        pause(cycles_now(), i2c.low);
        hal_pin_write(bus.scl, true);
        int e = scl_rises(bus);
        pause(cycles_now(), i2c.high);
        hal_pin_write(bus.sda, true);
        if (e)
            return e;
        pause(cycles_now(), SDA_HOLD + i2c.low); /* free for a whole low phase before the next START */
        if (hal_pin_read(bus.sda))
            return HAL_OK;
    }
    return HAL_EBUS;
}

/* START and the address. Somebody may still hold a line, for example because the last
 * transfer ended with a reset of this chip. */
static int i2c_start(hal_i2c bus, uint32_t address) {
    int e = scl_rises(bus);
    if (!e && !hal_pin_read(bus.sda))
        e = i2c_stop(bus);
    if (e)
        return e;
    pause(cycles_now(), SDA_HOLD + i2c.low);
    hal_pin_write(bus.sda, false);
    pause(cycles_now(), i2c.high);
    hal_pin_write(bus.scl, false);
    return i2c_put(bus, address);
}

/* What went wrong first counts, but a clock that is stuck explains everything else. */
static int i2c_end(hal_i2c bus, int e) {
    int stopped = e == HAL_ETIMEOUT ? e : i2c_stop(bus);
    hal_pin_write(bus.sda, true); /* in every case nothing is held any more */
    hal_pin_write(bus.scl, true);
    return e && stopped != HAL_ETIMEOUT ? e : stopped;
}

void hal_i2c_init(hal_i2c bus, uint32_t hertz) {
    hertz = hertz > 400000 ? 400000 : hertz < 1000 ? 1000 : hertz;
    /* UM10204 table 10 wants SCL low for 1.3 us at least, or for 4.7 up to 100 kHz, where half
     * a period is more. It wants SCL high for 0.6 or 4 us, counted from 70 % of the supply. A
     * wire that rises as slowly as allowed gets there up to 0.34 or 1.14 us after the pin has
     * seen it high. */
    uint32_t period = 80000000 / hertz + 1;
    uint32_t low = period / 2;
    uint32_t high = hertz > 100000 ? AT_LEAST_NS(600 + 340) : AT_LEAST_NS(4000 + 1140);
    if (low < AT_LEAST_NS(1300))
        low = AT_LEAST_NS(1300);
    if (high < period - low - AROUND)
        high = period - low - AROUND;
    i2c.low = low - SDA_HOLD;
    i2c.high = high;
    hal_pin_write(bus.sda, true);
    hal_pin_write(bus.scl, true);
    hal_pin_mode(bus.sda, HAL_OUT_OPEN_DRAIN);
    hal_pin_mode(bus.scl, HAL_OUT_OPEN_DRAIN);
}

int hal_i2c_write(hal_i2c bus, uint8_t address, const uint8_t *data, size_t n) {
    int e = i2c_start(bus, address << 1);
    while (!e && n--)
        e = i2c_put(bus, *data++);
    return i2c_end(bus, e);
}

int hal_i2c_read(hal_i2c bus, uint8_t address, uint8_t *data, size_t n) {
    int e = i2c_start(bus, address << 1 | 1);
    while (!e && n--) {
        int byte = i2c_get(bus, n == 0);
        if (byte < 0)
            e = byte;
        else
            *data++ = (uint8_t)byte;
    }
    return i2c_end(bus, e);
}

int hal_i2c_write_read(hal_i2c bus, uint8_t address, const uint8_t *out, size_t n, uint8_t *in, size_t m) {
    int e = i2c_start(bus, address << 1);
    while (!e && n--)
        e = i2c_put(bus, *out++);
    if (e)
        return i2c_end(bus, e);
    /* Another START needs both lines up. This chip has let go of SDA for the last acknowledge,
     * and hal_i2c_read() waits for SCL. */
    pause(cycles_now(), SDA_HOLD + i2c.low);
    if (!hal_pin_read(bus.sda))
        return i2c_end(bus, HAL_EBUS);
    hal_pin_write(bus.scl, true);
    return hal_i2c_read(bus, address, in, m);
}
