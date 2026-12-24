#include "max7219_drv.h"

enum { DIGIT = 1, DECODE = 9, INTENSITY, SCAN_LIMIT, ON, TEST = 15 };

/* The chip wants 50 ns for each half of a clock. */
static void put(const max7219 *d, uint8_t at, uint8_t value) {
    uint16_t out = (uint16_t)(at << 8 | value);
    hal_pin_write(d->load, false);
    for (int bit = 15; bit >= 0; bit--) {
        hal_pin_write(d->din, out >> bit & 1);
        hal_delay_us(1);
        hal_pin_write(d->clk, true);
        hal_delay_us(1);
        hal_pin_write(d->clk, false);
    }
    hal_pin_write(d->load, true);
    hal_delay_us(1);
}

int max7219_start(const max7219 *d, int digits, uint8_t decode) {
    if (digits < 1 || digits > 8)
        return HAL_ERANGE;
    hal_pin_write(d->load, true);
    hal_pin_write(d->clk, false);
    hal_pin_write(d->din, false);
    hal_pin_mode(d->load, HAL_OUT);
    hal_pin_mode(d->clk, HAL_OUT);
    hal_pin_mode(d->din, HAL_OUT);
    put(d, ON, 0);
    put(d, TEST, 0);
    put(d, SCAN_LIMIT, (uint8_t)(digits - 1));
    put(d, DECODE, decode);
    put(d, INTENSITY, 0);
    for (int i = 0; i < digits; i++)
        put(d, (uint8_t)(DIGIT + i), decode >> i & 1 ? MAX7219_BLANK : 0);
    return 0;
}

int max7219_brightness(const max7219 *d, int level) {
    if (level < 0 || level > 15)
        return HAL_ERANGE;
    put(d, INTENSITY, (uint8_t)level);
    return 0;
}

int max7219_digit(const max7219 *d, int digit, uint8_t value) {
    if (digit < 0 || digit > 7)
        return HAL_ERANGE;
    put(d, (uint8_t)(DIGIT + digit), value);
    return 0;
}

void max7219_on(const max7219 *d, bool on) {
    put(d, ON, on);
}
