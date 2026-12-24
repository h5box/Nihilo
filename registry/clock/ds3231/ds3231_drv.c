#include "ds3231_drv.h"

enum { SECONDS = 0x00, ALARM1 = 0x07, CONTROL = 0x0e, STATUS = 0x0f, WARM = 0x11 };
enum { STOPPED = 0x80, FLAGS = 0x03 };

static uint8_t bcd(uint32_t n) {
    return (uint8_t)((n / 10) << 4 | n % 10);
}
static uint8_t number(uint8_t b) {
    return (uint8_t)((b >> 4) * 10 + (b & 15));
}

static int put(hal_i2c bus, uint8_t address, uint8_t at, uint8_t value) {
    uint8_t out[2] = {at, value};
    return hal_i2c_write(bus, address, out, sizeof out);
}
static int get(hal_i2c bus, uint8_t address, uint8_t at, uint8_t *in, size_t n) {
    return hal_i2c_write_read(bus, address, &at, 1, in, n);
}

int ds3231_set(hal_i2c bus, uint8_t address, const ds3231_time *t) {
    uint8_t out[8] = {SECONDS,    bcd(t->second), bcd(t->minute), bcd(t->hour),
                      t->weekday, bcd(t->date),   bcd(t->month),  bcd(t->year % 100u)};
    uint8_t status;
    int e = hal_i2c_write(bus, address, out, sizeof out);
    if (!e)
        e = get(bus, address, STATUS, &status, 1);
    return e ? e : put(bus, address, STATUS, (uint8_t)(status & ~STOPPED));
}

int ds3231_get(hal_i2c bus, uint8_t address, ds3231_time *t) {
    uint8_t in[7], status;
    int e = get(bus, address, SECONDS, in, sizeof in);
    if (!e)
        e = get(bus, address, STATUS, &status, 1);
    if (e)
        return e;
    *t = (ds3231_time){.year = (uint16_t)(2000 + number(in[6])),
                       .month = number(in[5] & 0x1f),
                       .date = number(in[4]),
                       .hour = number(in[2] & 0x3f),
                       .minute = number(in[1]),
                       .second = number(in[0]),
                       .weekday = in[3]};
    return status & STOPPED ? HAL_EDATA : 0;
}

int ds3231_alarm(hal_i2c bus, uint8_t address, uint8_t hour, uint8_t minute, uint8_t second) {
    uint8_t out[5] = {ALARM1, bcd(second), bcd(minute), bcd(hour), 0x80};
    int e = hal_i2c_write(bus, address, out, sizeof out);
    if (!e)
        e = ds3231_quiet(bus, address);
    return e ? e : put(bus, address, CONTROL, 0x05); /* interrupts and not waves, from alarm 1 */
}

int ds3231_quiet(hal_i2c bus, uint8_t address) {
    uint8_t status;
    int e = get(bus, address, STATUS, &status, 1);
    return e ? e : put(bus, address, STATUS, (uint8_t)(status & ~FLAGS));
}

int ds3231_centidegrees(hal_i2c bus, uint8_t address, int32_t *temperature) {
    uint8_t in[2];
    int e = get(bus, address, WARM, in, 2);
    if (!e)
        *temperature = (int8_t)in[0] * 100 + (in[1] >> 6) * 25;
    return e;
}
