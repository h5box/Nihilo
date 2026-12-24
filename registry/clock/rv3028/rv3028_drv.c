#include "rv3028_drv.h"

enum { SECONDS = 0x00, ALARM = 0x07, TIMER = 0x0a, STATUS = 0x0e, CONTROL1 = 0x0f, CONTROL2 = 0x10, EVENT = 0x13 };
enum { STAMP = 0x14, UNIX = 0x1b, EEADDR = 0x25, EECMD = 0x27, CLOCK = 0x35, BACKUP = 0x37 };
enum { BUSY = 0x80, PORF = 0x01, EERD = 0x08, OFF = 0x80 };
enum { STAMPS = 0x80, TIE = 0x10, AIE = 0x08, EIE = 0x04, RESET = 0x01 };
enum { SWITCHES = 0x0c, REFRESH = 0x12, WRITE = 0x21 };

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
static int change(hal_i2c bus, uint8_t address, uint8_t at, uint8_t clear, uint8_t set) {
    uint8_t v;
    int e = get(bus, address, at, &v, 1);
    return e ? e : put(bus, address, at, (uint8_t)((v & ~clear) | set));
}

/* Until the EEPROM is ready. */
static int settle(hal_i2c bus, uint8_t address, uint32_t patience_ms) {
    for (uint8_t v;; patience_ms--) {
        int e = get(bus, address, STATUS, &v, 1);
        if (!e && !(v & BUSY))
            return 0;
        if (!patience_ms)
            return e ? e : HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
}

int rv3028_start(hal_i2c bus, uint8_t address, uint32_t patience_ms) {
    return settle(bus, address, patience_ms);
}

static int command(hal_i2c bus, uint8_t address, uint8_t job) {
    int e = put(bus, address, EECMD, 0);
    if (!e)
        e = put(bus, address, EECMD, job);
    /* A byte takes 16 ms and at most 30 ms. */
    return e ? e : settle(bus, address, 40);
}

static int keep(hal_i2c bus, uint8_t address, uint8_t at, uint8_t value) {
    uint8_t out[3] = {EEADDR, at, value};
    int e = hal_i2c_write(bus, address, out, sizeof out);
    return e ? e : command(bus, address, WRITE);
}

int rv3028_configure(hal_i2c bus, uint8_t address, uint8_t wave, uint8_t backup) {
    uint8_t is[3];
    int e = settle(bus, address, 100);
    /* The EEPROM is out of reach while the switch to VBACKUP is on, and must not be read over what changes. */
    if (!e)
        e = change(bus, address, CONTROL1, 0, EERD);
    if (!e)
        e = change(bus, address, BACKUP, SWITCHES, 0);
    if (!e)
        e = command(bus, address, REFRESH);
    if (!e)
        e = get(bus, address, CLOCK, is, sizeof is);
    /* The highest bit of the last byte belongs to the calibration, 0x10 is always 1. */
    backup = (uint8_t)((backup & 0x2f) | (is[2] & 0xc0) | 0x10);
    wave = (uint8_t)((wave & 0x87) | (is[0] & 0x48));
    if (!e && wave != is[0])
        e = keep(bus, address, CLOCK, wave);
    if (!e && backup != is[2]) {
        if (is[2] & SWITCHES)
            e = change(bus, address, BACKUP, SWITCHES, 0);
        if (!e)
            e = keep(bus, address, BACKUP, backup);
    }
    if (!e)
        e = change(bus, address, CLOCK, 0xff, wave);
    if (!e)
        e = change(bus, address, BACKUP, 0xff, backup);
    return e ? e : change(bus, address, CONTROL1, EERD, 0);
}

int rv3028_set(hal_i2c bus, uint8_t address, const rv3028_time *t) {
    uint8_t out[8] = {SECONDS,    bcd(t->second), bcd(t->minute), bcd(t->hour),
                      t->weekday, bcd(t->date),   bcd(t->month),  bcd(t->year % 100u)};
    int e = hal_i2c_write(bus, address, out, sizeof out);
    /* Flags are kept by 1. */
    return e ? e : put(bus, address, STATUS, (uint8_t)~PORF);
}

static rv3028_time decoded(const uint8_t clock[3], const uint8_t date[3]) {
    return (rv3028_time){.year = (uint16_t)(2000 + number(date[2])),
                         .month = number(date[1]),
                         .date = number(date[0]),
                         .hour = number(clock[2]),
                         .minute = number(clock[1]),
                         .second = number(clock[0])};
}

int rv3028_get(hal_i2c bus, uint8_t address, rv3028_time *t) {
    uint8_t in[7], status;
    int e = get(bus, address, SECONDS, in, sizeof in);
    if (!e)
        e = get(bus, address, STATUS, &status, 1);
    if (e)
        return e;
    *t = decoded(in, in + 4);
    t->weekday = in[3];
    return status & PORF ? HAL_EDATA : 0;
}

int rv3028_set_unix(hal_i2c bus, uint8_t address, uint32_t seconds) {
    uint8_t out[5] = {UNIX, (uint8_t)seconds, (uint8_t)(seconds >> 8), (uint8_t)(seconds >> 16),
                      (uint8_t)(seconds >> 24)};
    /* So that no second falls into the transfer and is lost. */
    int e = change(bus, address, CONTROL2, 0, RESET);
    return e ? e : hal_i2c_write(bus, address, out, sizeof out);
}

int rv3028_get_unix(hal_i2c bus, uint8_t address, uint32_t *seconds) {
    /* It goes on while it is read: twice the same is right. */
    uint32_t last = 0;
    for (int i = 0; i < 4; i++) {
        uint8_t in[4];
        int e = get(bus, address, UNIX, in, sizeof in);
        if (e)
            return e;
        *seconds = in[0] | (uint32_t)in[1] << 8 | (uint32_t)in[2] << 16 | (uint32_t)in[3] << 24;
        if (i && *seconds == last)
            return 0;
        last = *seconds;
    }
    return HAL_EBUS;
}

int rv3028_alarm(hal_i2c bus, uint8_t address, uint8_t hour, uint8_t minute) {
    uint8_t out[4] = {ALARM, bcd(minute), bcd(hour), OFF};
    int e = change(bus, address, CONTROL2, AIE, 0);
    if (!e)
        e = hal_i2c_write(bus, address, out, sizeof out);
    if (!e)
        e = put(bus, address, STATUS, (uint8_t)~RV3028_ALARM);
    return e ? e : change(bus, address, CONTROL2, 0, AIE);
}

int rv3028_every(hal_i2c bus, uint8_t address, uint16_t seconds) {
    uint8_t out[3] = {TIMER, (uint8_t)seconds, (uint8_t)(seconds >> 8)};
    if (seconds > 4095)
        return HAL_ERANGE;
    int e = change(bus, address, CONTROL1, 0x87, 0);
    if (!e)
        e = change(bus, address, CONTROL2, TIE, 0);
    if (e || !seconds)
        return e;
    e = hal_i2c_write(bus, address, out, sizeof out);
    if (!e)
        e = put(bus, address, STATUS, (uint8_t)~RV3028_TIMER);
    if (!e)
        e = change(bus, address, CONTROL2, 0, TIE);
    /* Again and again, by seconds. */
    return e ? e : change(bus, address, CONTROL1, 0, 0x86);
}

int rv3028_watch(hal_i2c bus, uint8_t address, bool rising) {
    int e = change(bus, address, CONTROL2, STAMPS | EIE, 0);
    if (!e)
        e = put(bus, address, STATUS, (uint8_t)~RV3028_EVENT);
    /* The counter and the times are set back. */
    if (!e)
        e = put(bus, address, EVENT, rising ? 0x44 : 0x04);
    return e ? e : change(bus, address, CONTROL2, 0, STAMPS | EIE);
}

int rv3028_event(hal_i2c bus, uint8_t address, rv3028_time *t, uint8_t *count) {
    uint8_t in[7];
    int e = get(bus, address, STAMP, in, sizeof in);
    if (e)
        return e;
    *count = in[0];
    *t = decoded(in + 1, in + 4);
    return 0;
}

int rv3028_quiet(hal_i2c bus, uint8_t address, uint8_t *what) {
    uint8_t v;
    int e = get(bus, address, STATUS, &v, 1);
    if (e)
        return e;
    *what = v & (RV3028_EVENT | RV3028_ALARM | RV3028_TIMER | RV3028_BACKED);
    /* Only the flags that have been seen: one that comes now stays. */
    return put(bus, address, STATUS, (uint8_t) ~*what);
}
