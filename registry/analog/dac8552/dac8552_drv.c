#include "dac8552_drv.h"

enum { LOAD_A = 0x10, LOAD_B = 0x20, BUFFER_B = 0x04 };

/* The chip wants 23 ns for each half of a clock and 100 ns from the last bit to the next SYNC. */
static void send(const dac8552 *d, uint8_t control, uint16_t data) {
    uint32_t out = (uint32_t)control << 16 | data;
    hal_pin_write(d->sync, false);
    for (int bit = 23; bit >= 0; bit--) {
        hal_pin_write(d->sclk, true);
        hal_pin_write(d->din, out >> bit & 1);
        hal_delay_us(1);
        hal_pin_write(d->sclk, false);
        hal_delay_us(1);
    }
    hal_pin_write(d->sync, true);
    hal_delay_us(1);
}

void dac8552_init(const dac8552 *d) {
    hal_pin_write(d->sync, true);
    hal_pin_write(d->sclk, false);
    hal_pin_write(d->din, false);
    hal_pin_mode(d->sync, HAL_OUT);
    hal_pin_mode(d->sclk, HAL_OUT);
    hal_pin_mode(d->din, HAL_OUT);
    hal_delay_us(1);
}

static uint8_t only(dac8552_output which) {
    return which == DAC8552_B ? LOAD_B | BUFFER_B : LOAD_A;
}

void dac8552_set(const dac8552 *d, dac8552_output which, uint16_t code) {
    send(d, only(which), code);
}

void dac8552_set_both(const dac8552 *d, uint16_t a, uint16_t b) {
    send(d, 0, a);
    send(d, BUFFER_B | LOAD_A | LOAD_B, b);
}

void dac8552_off(const dac8552 *d, dac8552_output which, dac8552_rest rest) {
    send(d, (uint8_t)(only(which) | rest), 0);
}
