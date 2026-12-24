#include "pca9685_drv.h"

enum { MODE1 = 0x00, LED0_ON_L = 0x06, ALL_LED_OFF_H = 0xfd, PRE_SCALE = 0xfe };
enum { RESTART = 0x80, INCREMENT = 0x20, SLEEP = 0x10, FULL = 0x10 };

static uint32_t prescale(uint32_t hertz) {
    uint32_t n;
    if (hertz < 24)
        hertz = 24;
    n = (25000000u / 4096 + hertz / 2) / hertz; /* 6103.5, so the last digit does not matter */
    return n < 4 ? 3 : n > 256 ? 255 : n - 1;
}

static int put(hal_i2c bus, uint8_t address, uint8_t at, uint8_t value) {
    uint8_t out[2] = {at, value};
    return hal_i2c_write(bus, address, out, sizeof out);
}

int pca9685_start(hal_i2c bus, uint8_t address, uint32_t hertz) {
    /* ALLCALL goes with the first write: until then the chip answers to 0x70, too. */
    int e = put(bus, address, MODE1, INCREMENT | SLEEP);
    if (!e)
        e = put(bus, address, ALL_LED_OFF_H, FULL);
    if (!e)
        e = put(bus, address, PRE_SCALE, (uint8_t)prescale(hertz));
    if (!e)
        e = put(bus, address, MODE1, INCREMENT);
    hal_delay_us(500);
    return e;
}

uint32_t pca9685_millihertz(uint32_t hertz) {
    return 6103516u / (prescale(hertz) + 1);
}

int pca9685_duty(hal_i2c bus, uint8_t address, int output, uint32_t counts) {
    uint8_t out[5] = {0};
    if (output < 0 || output > 15)
        return HAL_ERANGE;
    out[0] = (uint8_t)(LED0_ON_L + 4 * output);
    if (counts >= 4096) {
        out[2] = FULL;
    } else if (!counts) {
        out[4] = FULL;
    } else {
        out[3] = (uint8_t)counts;
        out[4] = (uint8_t)(counts >> 8);
    }
    return hal_i2c_write(bus, address, out, sizeof out);
}

int pca9685_pulse(hal_i2c bus, uint8_t address, uint32_t hertz, int output, uint32_t us) {
    uint32_t steps = prescale(hertz) + 1; /* a count takes so many times 40 ns */
    if (us > 50000)
        return HAL_ERANGE;
    return pca9685_duty(bus, address, output, (us * 25 + steps / 2) / steps);
}
