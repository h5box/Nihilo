/* PCF8563 against rev. 10 of its data sheet: tables 4 to 27, figure 10, section 9.6. */
#include "bench.h"

extern const nh_model pcf8563;

static bench *powered(void) {
    bench *b = bench_new(&pcf8563, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3.3);
    bench_pull_up(b, PIN_INT);
    bench_power(b, true);
    uint8_t zero = 0;
    CHECK(bench_i2c_write(b, PORT_I2C, &zero, 1, true) == -1);
    bench_run(b, 310 * NH_MS);
    return b;
}

#define PUT(b, ...)                                                                                                    \
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){__VA_ARGS__}, sizeof((const uint8_t[]){__VA_ARGS__}),         \
                          true) == (int)sizeof((const uint8_t[]){__VA_ARGS__}))

static uint8_t one(bench *b, uint8_t at) {
    uint8_t in;
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, &in, 1) == 1);
    return in;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static void at_first(void) {
    bench *b = powered();
    CHECK(one(b, 0) == 0x08);
    CHECK(one(b, 1) == 0x00);
    CHECK(one(b, 2) & 0x80);
    for (uint8_t at = 9; at <= 12; at++)
        CHECK(one(b, at) & 0x80);
    CHECK((one(b, 13) & 0x83) == 0x80);
    CHECK((one(b, 14) & 0x83) == 0x03);
    /* The address counts on and round: four bits. */
    PUT(b, 0xff, 0x55, 0x08);
    CHECK(one(b, 0x0f) == 0x55 && one(b, 0x00) == 0x08);
    /* CLKOUT. */
    static const double hertz[4] = {32768, 1024, 32, 1};
    for (uint8_t i = 0; i < 4; i++) {
        PUT(b, 0x0d, 0x80 | i);
        CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), hertz[i], hertz[i] * 1e-9);
    }
    PUT(b, 0x0d, 0);
    CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), 0, 0);
    /* STOP ends all but the 32 kHz. */
    PUT(b, 0x0d, 0x81);
    PUT(b, 0x00, 0x20);
    CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), 0, 0);
    PUT(b, 0x0d, 0x80);
    CHECK_NEAR(bench_hertz(b, PIN_CLKOUT, NULL), 32768, 1e-4);
    bench_free(b);
}

/* Sets this second and compares the next, which comes 0.5078 s to 0.5080 s after STOP. */
static void after(const uint8_t from[7], const uint8_t to[7]) {
    bench *b = powered();
    uint8_t out[8] = {2};
    for (int i = 0; i < 7; i++)
        out[i + 1] = from[i];
    PUT(b, 0, 0x20);
    CHECK(bench_i2c_write(b, PORT_I2C, out, 8, true) == 8);
    later(b, 2 * NH_S);
    PUT(b, 0, 0);
    later(b, 507813 * NH_US);
    CHECK(one(b, 2) == from[0]);
    PUT(b, 2);
    later(b, 122 * NH_US);
    for (uint8_t i = 0; i < 7; i++)
        CHECK(one(b, (uint8_t)(2 + i)) == to[i]);
    PUT(b, 2);
    later(b, 999 * NH_MS);
    CHECK(one(b, 2) == to[0]);
    PUT(b, 2);
    later(b, 1 * NH_MS);
    CHECK(one(b, 2) == to[0] + 1);
    bench_free(b);
}
#define DATE(...) ((const uint8_t[7]){__VA_ARGS__})

static void calendar(void) {
    after(DATE(0x59, 0x59, 0x23, 0x28, 6, 0x02, 0x28), DATE(0, 0, 0, 0x29, 0, 0x02, 0x28));
    after(DATE(0x59, 0x59, 0x23, 0x28, 0, 0x02, 0x27), DATE(0, 0, 0, 0x01, 1, 0x03, 0x27));
    after(DATE(0x59, 0x59, 0x23, 0x28, 0, 0x02, 0x00), DATE(0, 0, 0, 0x29, 1, 0x02, 0x00));
    after(DATE(0x59, 0x59, 0x23, 0x31, 4, 0x12, 0x99), DATE(0, 0, 0, 0x01, 5, 0x81, 0x00));
    after(DATE(0x59, 0x59, 0x23, 0x31, 4, 0x92, 0x99), DATE(0, 0, 0, 0x01, 5, 0x01, 0x00));
    after(DATE(0x59, 0x09, 0x19, 0x31, 4, 0x12, 0x99), DATE(0, 0x10, 0x19, 0x31, 4, 0x12, 0x99));
    /* The flag of lost time stays until it is written. */
    after(DATE(0x86, 0x59, 0x23, 0x31, 4, 0x12, 0x99), DATE(0x87, 0x59, 0x23, 0x31, 4, 0x12, 0x99));
}

static void set(bench *b, uint8_t second, uint8_t minute, uint8_t hour, uint8_t day, uint8_t weekday) {
    PUT(b, 0, 0x20);
    PUT(b, 2, second, minute, hour, day, weekday, 0x05, 0x27);
    PUT(b, 0, 0);
}

static void alarms(void) {
    bench *b = powered();
    /* Each day at 07:30. */
    PUT(b, 0x09, 0x30, 0x07, 0x80, 0x80);
    PUT(b, 0x01, 0x02);
    set(b, 0x59, 0x29, 0x07, 0x04, 2);
    CHECK(bench_level(b, PIN_INT));
    later(b, 600 * NH_MS);
    CHECK(!bench_level(b, PIN_INT) && one(b, 1) == 0x0a);
    /* A 1 keeps the flag, a 0 clears it, and it does not come again in the same minute. */
    PUT(b, 0x01, 0x0a);
    CHECK(!bench_level(b, PIN_INT));
    PUT(b, 0x01, 0x02);
    CHECK(bench_level(b, PIN_INT));
    later(b, 61 * NH_S);
    CHECK(bench_level(b, PIN_INT));
    /* A 1 cannot set it, nor does a time written that matches. */
    PUT(b, 0x01, 0x0a);
    CHECK(one(b, 1) == 0x02);
    set(b, 0x10, 0x30, 0x07, 0x04, 2);
    later(b, 2 * NH_S);
    CHECK(one(b, 1) == 0x02);
    /* Only on the fifth, and only on day 3 of the week. */
    PUT(b, 0x09, 0x80, 0x80, 0x05, 0x03);
    set(b, 0x59, 0x59, 0x23, 0x04, 3);
    later(b, 600 * NH_MS);
    CHECK(one(b, 1) == 0x02);
    set(b, 0x59, 0x59, 0x23, 0x04, 2);
    later(b, 600 * NH_MS);
    CHECK(one(b, 1) == 0x0a);
    bench_free(b);
}

static void timers(void) {
    bench *b = powered();
    /* 100 steps of 1/64 s: 1.5625 s, again and again. */
    PUT(b, 0x01, 0x01);
    PUT(b, 0x0e, 0x81, 100);
    CHECK(one(b, 0x0f) == 100);
    later(b, 1000 * NH_MS);
    CHECK(one(b, 0x0f) == 36);
    later(b, 562 * NH_MS);
    CHECK(bench_level(b, PIN_INT));
    later(b, 1 * NH_MS);
    CHECK(!bench_level(b, PIN_INT) && one(b, 1) == 0x05);
    PUT(b, 0x01, 0x01);
    CHECK(bench_level(b, PIN_INT));
    later(b, 1561 * NH_MS);
    CHECK(bench_level(b, PIN_INT));
    later(b, 1 * NH_MS);
    CHECK(!bench_level(b, PIN_INT));
    /* Pulses of table 7: 1/4096 s each 2/4096 s, half of it with a count of 1. */
    PUT(b, 0x01, 0x11);
    for (uint8_t n = 1; n <= 2; n++) {
        PUT(b, 0x0e, 0x80, n);
        later(b, 10 * NH_MS);
        const bench_edge *list;
        int count = bench_edges(b, &list);
        nh_time fall = 0, rise = 0, before = 0;
        for (int i = 0; i < count; i++) {
            if (list[i].pin != PIN_INT)
                continue;
            if (list[i].high) {
                rise = list[i].at;
            } else {
                before = fall;
                fall = list[i].at;
            }
        }
        CHECK_NEAR((double)(fall - before) * 1e-12, n / 4096.0, 1e-9);
        rise = rise > fall ? rise - fall : rise - before;
        CHECK_NEAR((double)rise * 1e-12, n / 8192.0, 1e-9);
    }
    /* 0 ends it. */
    PUT(b, 0x0f, 0);
    PUT(b, 0x01, 0x01);
    later(b, 1 * NH_S);
    CHECK(one(b, 1) == 0x01);
    bench_free(b);
}

static void a_transfer_that_does_not_end(void) {
    bench *b = powered();
    set(b, 0x10, 0, 0, 1, 0);
    later(b, 500 * NH_MS);
    /* A second that falls into a transfer waits for its end. */
    uint8_t at = 2, in;
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1);
    later(b, 400 * NH_MS);
    CHECK(bench_i2c_read(b, PORT_I2C, &in, 1) == 1 && in == 0x10);
    CHECK(one(b, 2) == 0x11);
    CHECK(bench_faults(b) == 0);
    /* Two of them do not: 12 and not 13. */
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1);
    later(b, 1700 * NH_MS);
    CHECK(bench_faults(b) == 1);
    CHECK(one(b, 2) == 0x12);
    bench_free(b);
}

int main(void) {
    at_first();
    calendar();
    alarms();
    timers();
    a_transfer_that_does_not_end();
    return 0;
}
