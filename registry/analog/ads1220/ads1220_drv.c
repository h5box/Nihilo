#include "ads1220_drv.h"

enum { RESET = 0x06, START = 0x08, POWER_DOWN = 0x02, RDATA = 0x10, RREG = 0x20, WREG = 0x40 };

/* Mode 1: the chip gives a bit when SCLK rises and takes one when it falls. */
static uint8_t swap(const ads1220 *d, uint8_t out) {
    uint8_t in = 0;
    for (int bit = 7; bit >= 0; bit--) {
        hal_pin_write(d->sclk, true);
        hal_pin_write(d->din, out >> bit & 1);
        hal_delay_us(1);
        in = (uint8_t)(in << 1 | hal_pin_read(d->dout));
        hal_pin_write(d->sclk, false);
        hal_delay_us(1);
    }
    return in;
}

static void select(const ads1220 *d, bool on) {
    hal_delay_us(1);
    hal_pin_write(d->cs, !on);
    hal_delay_us(1);
}

static void command(const ads1220 *d, uint8_t what) {
    select(d, true);
    swap(d, what);
    select(d, false);
}

int ads1220_start(const ads1220 *d) {
    hal_pin_write(d->cs, true);
    hal_pin_write(d->sclk, false);
    hal_pin_write(d->din, false);
    hal_pin_mode(d->cs, HAL_OUT);
    hal_pin_mode(d->sclk, HAL_OUT);
    hal_pin_mode(d->din, HAL_OUT);
    hal_pin_mode(d->dout, HAL_IN);
    hal_pin_mode(d->drdy, HAL_IN);
    command(d, RESET);
    hal_delay_us(60); /* 50 us and 32 cycles of 4.096 MHz */
    ads1220_set(d, ADS1220_SHORT, ADS1220_1000SPS, 0x15, 0);
    select(d, true);
    swap(d, RREG | 3);
    bool same = swap(d, 0) == ADS1220_SHORT;
    same = swap(d, 0) == ADS1220_1000SPS && same;
    same = swap(d, 0) == 0x15 && same;
    same = swap(d, 0) == 0 && same;
    select(d, false);
    ads1220_set(d, ADS1220_SHORT, ADS1220_1000SPS, 0, 0);
    return same ? 0 : HAL_EDATA;
}

void ads1220_set(const ads1220 *d, uint8_t inputs, uint8_t rate, uint8_t reference, uint8_t routes) {
    select(d, true);
    swap(d, WREG | 3);
    swap(d, inputs);
    swap(d, rate);
    swap(d, reference);
    swap(d, routes);
    select(d, false);
}

int ads1220_read(const ads1220 *d, uint32_t ms, int32_t *result) {
    command(d, START);
    uint32_t begin = hal_millis();
    while (hal_pin_read(d->drdy))
        if (hal_millis() - begin > ms)
            return HAL_ETIMEOUT;
    select(d, true);
    swap(d, RDATA);
    uint32_t raw = swap(d, 0);
    raw = raw << 8 | swap(d, 0);
    raw = raw << 8 | swap(d, 0);
    select(d, false);
    *result = (int32_t)(raw << 8) / 256;
    return 0;
}

int32_t ads1220_centidegrees(int32_t result) {
    return result / 1024 * 25 / 8;
}

void ads1220_sleep(const ads1220 *d) {
    command(d, POWER_DOWN);
}
