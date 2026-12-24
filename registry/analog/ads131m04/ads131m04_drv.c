#include "ads131m04_drv.h"

enum { ID = 0x00, MODE = 0x02, CLOCK = 0x03, GAIN = 0x04, CONFIG = 0x09 };
enum { NONE = 0x0000, RESET = 0x0011, STANDBY = 0x0022, WAKEUP = 0x0033, RREG = 0xa000, WREG = 0x6000 };
enum { DONE = 0xff24, ALL = 0x0f00, HIGH_RESOLUTION = 0x0002, WORDS = 6 };

/* Mode 1: the chip gives a bit when SCLK rises and takes one when it falls. */
static uint32_t swap(const ads131m04 *d, uint32_t out) {
    uint32_t in = 0;
    for (int bit = 23; bit >= 0; bit--) {
        hal_pin_write(d->sclk, true);
        hal_pin_write(d->din, out >> bit & 1);
        hal_delay_us(1);
        in = in << 1 | hal_pin_read(d->dout);
        hal_pin_write(d->sclk, false);
    }
    return in;
}

static uint16_t add(uint16_t sum, uint32_t word) {
    for (int bit = 23; bit >= 0; bit--)
        sum = (uint16_t)(sum << 1 ^ ((sum >> 15 ^ (word >> bit & 1)) ? 0x1021 : 0));
    return sum;
}

/* One frame. What comes back answers the command of the frame before. */
static int frame(const ads131m04 *d, uint16_t command, uint16_t value, uint16_t *answer, int32_t *results) {
    uint16_t sum = 0xffff;
    uint32_t in = 0;
    hal_pin_write(d->cs, false);
    for (int i = 0; i < WORDS; i++) {
        in = swap(d, i == 0 ? (uint32_t)command << 8 : i == 1 ? (uint32_t)value << 8 : 0);
        if (i == WORDS - 1)
            break;
        sum = add(sum, in);
        if (i == 0 && answer)
            *answer = (uint16_t)(in >> 8);
        if (i > 0 && results)
            results[i - 1] = (int32_t)(in << 8) / 256;
    }
    hal_pin_write(d->cs, true);
    return in >> 8 == sum ? 0 : HAL_EDATA;
}

static int ask(const ads131m04 *d, uint16_t command, uint16_t value, uint16_t *answer) {
    int e = frame(d, command, value, 0, 0);
    hal_delay_us(5);
    return e ? e : frame(d, NONE, 0, answer, 0);
}

static int put(const ads131m04 *d, uint8_t at, uint16_t value) {
    uint16_t answer = 0;
    int e = ask(d, (uint16_t)(WREG | at << 7), value, &answer);
    return e ? e : answer == (0x4000 | at << 7) ? 0 : HAL_EDATA;
}

int ads131m04_start(const ads131m04 *d) {
    hal_pin_write(d->cs, true);
    hal_pin_write(d->sclk, false);
    hal_pin_write(d->din, false);
    hal_pin_mode(d->cs, HAL_OUT);
    hal_pin_mode(d->sclk, HAL_OUT);
    hal_pin_mode(d->din, HAL_OUT);
    hal_pin_mode(d->dout, HAL_IN);
    hal_pin_mode(d->drdy, HAL_IN);
    hal_sleep_ms(1);
    uint16_t answer = 0;
    /* The first frame may find the chip with words of 16 bits, so its sum says nothing. */
    frame(d, RESET, 0, 0, 0);
    hal_delay_us(5);
    int e = frame(d, RREG | ID << 7, 0, &answer, 0);
    if (!e && answer != DONE)
        e = HAL_EDATA;
    if (!e)
        e = frame(d, NONE, 0, &answer, 0);
    if (!e && answer >> 8 != 0x24)
        e = HAL_EDATA;
    /* Clears the note of the reset. */
    return e ? e : put(d, MODE, 0x0110);
}

int ads131m04_set(const ads131m04 *d, uint8_t rate, const uint8_t gains[4]) {
    uint16_t all = 0;
    for (int i = 0; i < 4; i++)
        all |= (uint16_t)(gains[i] << (4 * i));
    int e = put(d, GAIN, all);
    if (!e)
        e = put(d, CLOCK, (uint16_t)(ALL | rate << 2 | HIGH_RESOLUTION));
    /* The filter needs three periods. */
    int32_t none[4];
    for (int i = 0; i < 3 && !e; i++)
        e = ads131m04_read(d, 20, none);
    return e;
}

int ads131m04_source(const ads131m04 *d, uint8_t channel, uint8_t source) {
    return put(d, (uint8_t)(CONFIG + 5 * channel), source);
}

int ads131m04_read(const ads131m04 *d, uint32_t ms, int32_t results[4]) {
    uint32_t begin = hal_millis();
    while (hal_pin_read(d->drdy))
        if (hal_millis() - begin > ms)
            return HAL_ETIMEOUT;
    return frame(d, NONE, 0, 0, results);
}

int ads131m04_sleep(const ads131m04 *d) {
    return frame(d, STANDBY, 0, 0, 0);
}
int ads131m04_wake(const ads131m04 *d) {
    return frame(d, WAKEUP, 0, 0, 0);
}
