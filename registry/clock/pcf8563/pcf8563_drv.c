#include "pcf8563_drv.h"

enum { CONTROL1 = 0x00, CONTROL2 = 0x01, SECONDS = 0x02, ALARM = 0x09, CLKOUT = 0x0d, TIMER_CONTROL = 0x0e };
enum { STOP = 0x20, AF = 0x08, TF = 0x04, AIE = 0x02, TIE = 0x01, VL = 0x80, OFF = 0x80 };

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

int pcf8563_start(hal_i2c bus, uint8_t address, uint32_t patience_ms) {
    int e;
    while ((e = put(bus, address, CONTROL1, 0)) && patience_ms) {
        uint32_t nap = patience_ms < 10 ? patience_ms : 10;
        hal_sleep_ms(nap);
        patience_ms -= nap;
    }
    return e ? e : put(bus, address, CLKOUT, 0);
}

int pcf8563_set(hal_i2c bus, uint8_t address, const pcf8563_time *t) {
    uint8_t out[8] = {SECONDS,      bcd(t->second), bcd(t->minute), bcd(t->hour),
                      bcd(t->date), t->weekday,     bcd(t->month),  bcd(t->year % 100u)};
    int e = put(bus, address, CONTROL1, STOP);
    if (!e)
        e = hal_i2c_write(bus, address, out, sizeof out);
    return e ? e : put(bus, address, CONTROL1, 0);
}

int pcf8563_get(hal_i2c bus, uint8_t address, pcf8563_time *t) {
    uint8_t in[7];
    int e = get(bus, address, SECONDS, in, sizeof in);
    if (e)
        return e;
    /* The bits that mean nothing may read as anything. */
    *t = (pcf8563_time){.year = (uint16_t)(2000 + number(in[6])),
                        .month = number(in[5] & 0x1f),
                        .date = number(in[3] & 0x3f),
                        .hour = number(in[2] & 0x3f),
                        .minute = number(in[1] & 0x7f),
                        .second = number(in[0] & 0x7f),
                        .weekday = in[4] & 7};
    return in[0] & VL ? HAL_EDATA : 0;
}

/* Changes the enable bits and leaves the flags alone, which a 1 keeps. */
static int enable(hal_i2c bus, uint8_t address, uint8_t clear, uint8_t set) {
    uint8_t v;
    int e = get(bus, address, CONTROL2, &v, 1);
    return e ? e : put(bus, address, CONTROL2, (uint8_t)(((v & (AIE | TIE)) & ~clear) | set | ((AF | TF) & ~clear)));
}

int pcf8563_alarm(hal_i2c bus, uint8_t address, uint8_t hour, uint8_t minute) {
    uint8_t out[5] = {ALARM, bcd(minute), bcd(hour), OFF, OFF};
    int e = hal_i2c_write(bus, address, out, sizeof out);
    return e ? e : enable(bus, address, AF, AIE);
}

int pcf8563_every(hal_i2c bus, uint8_t address, uint8_t seconds) {
    /* Counts seconds; at rest minutes, which takes the least current. */
    uint8_t out[3] = {TIMER_CONTROL, seconds ? 0x82 : 0x03, seconds};
    int e = hal_i2c_write(bus, address, out, sizeof out);
    return e ? e : enable(bus, address, seconds ? TF : TF | TIE, seconds ? TIE : 0);
}

int pcf8563_quiet(hal_i2c bus, uint8_t address, uint8_t *who) {
    uint8_t v;
    int e = get(bus, address, CONTROL2, &v, 1);
    if (e)
        return e;
    *who = (uint8_t)((v & AF ? 1 : 0) | (v & TF ? 2 : 0));
    /* Only the flags that have been seen: one that comes now stays. */
    return put(bus, address, CONTROL2, (uint8_t)((v & (AIE | TIE)) | (~v & (AF | TF))));
}
