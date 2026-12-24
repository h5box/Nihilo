#include "cs1237_drv.h"

#define LONGEST_US 90  /* a pulse; after 100 the chip sleeps */
#define LONGEST_MS 500 /* three results at 10 a second, and one more */

void cs1237_init(cs1237 *c, hal_pin sclk, hal_pin dout) {
    c->sclk = sclk;
    c->dout = dout;
    hal_pin_mode(dout, HAL_IN_PULLUP);
    hal_pin_write(sclk, false);
    hal_pin_mode(sclk, HAL_OUT);
}

bool cs1237_ready(const cs1237 *c) {
    return !hal_pin_read(c->dout);
}

/* `count` pulses, each with a bit of `out`, highest first, or with one that is read. An interrupt
 * can hold one up for more than 100 us, and the chip sleeps then; when it wakes its line stays high
 * for three results. The 26th bit is always low: it tells whether that has happened. */
static uint32_t pulses(cs1237 *c, int count) {
    uint32_t in = 0;
    for (int i = 0; i < count; i++) {
        hal_pin_write(c->sclk, true);
        hal_delay_us(1);
        in = in << 1 | (uint32_t)hal_pin_read(c->dout);
        hal_pin_write(c->sclk, false);
        hal_delay_us(1);
    }
    return in;
}

static void send(cs1237 *c, int count, uint32_t out) {
    while (count--) {
        hal_pin_write(c->sclk, true);
        hal_pin_write(c->dout, out >> count & 1);
        hal_delay_us(1);
        hal_pin_write(c->sclk, false);
        hal_delay_us(1);
    }
}

int cs1237_read(cs1237 *c, int32_t *out) {
    if (!cs1237_ready(c))
        return HAL_EBUS;
    uint32_t bits = pulses(c, 24);
    if (pulses(c, 3) & 2) /* the third lets go of the line */
        return HAL_ELATE;
    *out = (int32_t)(bits << 8) >> 8;
    return HAL_OK;
}

/* Waits for a result that has just come. An older one may be replaced while it is read. */
static bool fresh(const cs1237 *c) {
    uint32_t since = hal_millis();
    for (bool gone = false; !gone || !cs1237_ready(c); gone |= !cs1237_ready(c))
        if (hal_millis() - since > LONGEST_MS)
            return false;
    return true;
}

/* 29 pulses and a command. Another pulse and eight bits of the register have to follow. */
static int command(cs1237 *c, uint8_t word) {
    if (!fresh(c))
        return HAL_ETIMEOUT;
    if (pulses(c, 29) & 8)
        return HAL_ELATE;
    hal_pin_mode(c->dout, HAL_OUT);
    send(c, 7, word);
    return HAL_OK;
}

int cs1237_set(cs1237 *c, cs1237_rate rate, cs1237_gain gain) {
    uint8_t wanted = (uint8_t)((unsigned)rate | (unsigned)gain);
    int e = command(c, 0x65);
    if (e)
        return e;
    send(c, 9, wanted);
    hal_pin_mode(c->dout, HAL_IN_PULLUP);
    pulses(c, 1);
    e = command(c, 0x56);
    if (e)
        return e;
    hal_pin_mode(c->dout, HAL_IN_PULLUP);
    uint8_t seen = (uint8_t)pulses(c, 9);
    pulses(c, 1);
    return seen == wanted ? HAL_OK : HAL_EDATA;
}
