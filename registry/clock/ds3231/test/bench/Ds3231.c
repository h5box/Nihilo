/* DS3231 against 19-5170 rev. 7: figure 1, table 2, the reset button of page 10. */
#include "bench.h"

extern const nh_model ds3231;

static bench *powered(void) {
    bench *b = bench_new(&ds3231, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_volts(b, PIN_VBAT, 3);
    bench_pull_up(b, PIN_INT);
    bench_pull_up(b, PIN_RST);
    bench_power(b, true);
    bench_run(b, 300 * NH_MS);
    return b;
}

#define PUT(b, ...)                                                                                                    \
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){__VA_ARGS__}, sizeof((const uint8_t[]){__VA_ARGS__}),         \
                          true) == (int)sizeof((const uint8_t[]){__VA_ARGS__}))

static void get(bench *b, uint8_t at, uint8_t *in, size_t n) {
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, n) == (int)n);
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static void at_first(void) {
    bench *b = powered();
    static const uint8_t expected[19] = {0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0x1c, 0x88, 0, 25, 0};
    uint8_t in[19];
    get(b, 0, in, 19);
    for (int i = 0; i < 19; i++)
        CHECK(in[i] == expected[i]);
    /* 32 kHz at first; a square wave where the control register asks for one. */
    CHECK_NEAR(bench_hertz(b, PIN_CLK32, NULL), 32768, 0);
    PUT(b, 0x0e, 0x18);
    CHECK_NEAR(bench_hertz(b, PIN_INT, NULL), 8192, 0);
    PUT(b, 0x0e, 0x1c);
    CHECK_NEAR(bench_hertz(b, PIN_INT, NULL), 0, 0);
    /* Two's complement, a quarter of a degree: -10.25 C. */
    bench_stimulus(b, STIM_TEMPERATURE, -10.25);
    PUT(b, 0x0e, 0x3c);
    get(b, 0x0e, in, 2);
    CHECK(in[0] == 0x3c && in[1] & 0x04);
    later(b, 200 * NH_MS);
    get(b, 0x0e, in, 5);
    CHECK(in[0] == 0x1c && !(in[1] & 0x04) && in[3] == 0xf5 && in[4] == 0xc0);
    bench_free(b);
}

/* Sets this second, waits for the next one and compares. */
static void after(bench *b, const uint8_t from[7], const uint8_t to[7]) {
    uint8_t out[8] = {0}, in[7];
    for (int i = 0; i < 7; i++)
        out[i + 1] = from[i];
    CHECK(bench_i2c_write(b, PORT_I2C, out, 8, true) == 8);
    later(b, 1100 * NH_MS);
    get(b, 0, in, 7);
    for (int i = 0; i < 7; i++)
        CHECK(in[i] == to[i]);
}
#define DATE(...) ((const uint8_t[7]){__VA_ARGS__})

static void calendar(void) {
    bench *b = powered();
    /* 2028 has a 29 February, 2027 has none. */
    after(b, DATE(0x59, 0x59, 0x23, 7, 0x28, 0x02, 0x28), DATE(0, 0, 0, 1, 0x29, 0x02, 0x28));
    after(b, DATE(0x59, 0x59, 0x23, 1, 0x28, 0x02, 0x27), DATE(0, 0, 0, 2, 0x01, 0x03, 0x27));
    after(b, DATE(0x59, 0x59, 0x23, 1, 0x30, 0x11, 0x27), DATE(0, 0, 0, 2, 0x01, 0x12, 0x27));
    /* The century bit. */
    after(b, DATE(0x59, 0x59, 0x23, 1, 0x31, 0x12, 0x99), DATE(0, 0, 0, 2, 0x01, 0x81, 0x00));
    /* Twelve hours: 11 PM, 12 AM, 12 PM, 1 PM. */
    after(b, DATE(0x59, 0x59, 0x71, 1, 0x05, 0x06, 0x27), DATE(0, 0, 0x52, 2, 0x06, 0x06, 0x27));
    after(b, DATE(0x59, 0x59, 0x51, 1, 0x05, 0x06, 0x27), DATE(0, 0, 0x72, 1, 0x05, 0x06, 0x27));
    after(b, DATE(0x59, 0x59, 0x72, 1, 0x05, 0x06, 0x27), DATE(0, 0, 0x61, 1, 0x05, 0x06, 0x27));
    bench_free(b);
}

static uint8_t rings(bench *b, const uint8_t from[7]) {
    uint8_t to[7], status;
    PUT(b, 0x0f, 0x00);
    uint8_t out[8] = {0};
    for (int i = 0; i < 7; i++)
        out[i + 1] = from[i];
    CHECK(bench_i2c_write(b, PORT_I2C, out, 8, true) == 8);
    later(b, 1100 * NH_MS);
    get(b, 0, to, 7);
    get(b, 0x0f, &status, 1);
    return status & 3;
}

static void alarms(void) {
    bench *b = powered();
    /* Alarm 1 on the 6th at 07:08:09, alarm 2 each day at 07:09. */
    PUT(b, 0x07, 0x09, 0x08, 0x07, 0x06, 0x09, 0x07, 0x80);
    PUT(b, 0x0e, 0x07);
    CHECK(rings(b, DATE(0x08, 0x08, 0x07, 3, 0x06, 0x05, 0x27)) == 1);
    CHECK(!bench_level(b, PIN_INT));
    CHECK(rings(b, DATE(0x08, 0x08, 0x07, 3, 0x07, 0x05, 0x27)) == 0);
    CHECK(bench_level(b, PIN_INT));
    CHECK(rings(b, DATE(0x59, 0x08, 0x07, 3, 0x07, 0x05, 0x27)) == 2);
    /* Only on day 3 of the week. */
    PUT(b, 0x0a, 0x43);
    CHECK(rings(b, DATE(0x08, 0x08, 0x07, 3, 0x07, 0x05, 0x27)) == 1);
    CHECK(rings(b, DATE(0x08, 0x08, 0x07, 4, 0x07, 0x05, 0x27)) == 0);
    /* A flag cannot be set, and is kept by a write of 1. */
    PUT(b, 0x0f, 0x03);
    CHECK(rings(b, DATE(0x10, 0x08, 0x07, 4, 0x07, 0x05, 0x27)) == 0);
    bench_free(b);
}

static void a_button_at_reset(void) {
    bench *b = powered();
    CHECK(bench_level(b, PIN_RST));
    bench_wire(b, PIN_RST, NH_LOW);
    later(b, 10 * NH_MS);
    CHECK(bench_drives(b, PIN_RST) == NH_LOW);
    later(b, 500 * NH_MS);
    CHECK(bench_drives(b, PIN_RST) == NH_Z);
    bench_wire(b, PIN_RST, NH_Z);
    later(b, 10 * NH_MS);
    CHECK(!bench_level(b, PIN_RST));
    later(b, 235 * NH_MS);
    CHECK(!bench_level(b, PIN_RST));
    later(b, 20 * NH_MS);
    CHECK(bench_level(b, PIN_RST));
    /* A supply that fails: low at once, and high 250 ms after it is back. */
    bench_volts(b, PIN_VCC, 2.4);
    later(b, 2 * NH_MS);
    CHECK(bench_drives(b, PIN_RST) == NH_LOW);
    bench_volts(b, PIN_VCC, 3.3);
    later(b, 245 * NH_MS);
    CHECK(bench_drives(b, PIN_RST) == NH_LOW);
    later(b, 10 * NH_MS);
    CHECK(bench_level(b, PIN_RST));
    bench_free(b);
}

int main(void) {
    at_first();
    calendar();
    alarms();
    a_button_at_reset();
    return 0;
}
