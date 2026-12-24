/* PCA9685 against its data sheet, rev. 4: example 1 of chapter 7.3.3, chapters 7.3.1.1, 7.3.5, 7.4, 7.6. */
#include "bench.h"

extern const nh_model pca9685;

static bench *powered(void) {
    bench *b = bench_new(&pca9685, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3.3);
    bench_wire(b, PIN_OE, NH_LOW);
    bench_power(b, true);
    return b;
}

static void put(bench *b, const uint8_t *bytes, int n) {
    CHECK(bench_i2c_write(b, PORT_I2C, bytes, (size_t)n, true) == n);
}
#define PUT(b, ...) put(b, (const uint8_t[]){__VA_ARGS__}, (int)sizeof((const uint8_t[]){__VA_ARGS__}))

static uint8_t get(bench *b, uint8_t at) {
    uint8_t in = 0;
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, &in, 1) == 1);
    return in;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

/* From now to the next change of the output. */
static nh_time until(bench *b, int pin, nh_out drive) {
    nh_time start = bench_now(b);
    while (bench_drives(b, pin) != drive && bench_now(b) < start + 100 * NH_MS)
        later(b, NH_US);
    CHECK(bench_drives(b, pin) == drive);
    return bench_now(b) - start;
}

static void at_first(void) {
    bench *b = powered();
    CHECK(get(b, 0x00) == 0x11 && get(b, 0x01) == 0x04 && get(b, 0x05) == 0xe0 && get(b, 0xfe) == 0x1e);
    CHECK(get(b, 0x09) == 0x10);
    CHECK(bench_drives(b, PIN_LED0) == NH_LOW && bench_drives(b, PIN_LED15) == NH_LOW);
    /* No less than 3, and only asleep. */
    PUT(b, 0xfe, 0x00);
    CHECK(get(b, 0xfe) == 3);
    PUT(b, 0xfe, 0x1e);
    PUT(b, 0x00, 0x20);
    PUT(b, 0xfe, 0x79);
    CHECK(get(b, 0xfe) == 0x1e);
    bench_free(b);
}

/* A delay of 10 % and a duty of 20 %: on at 409, off at 1228, at 200 Hz, where a count takes 1.24 us. */
static void delay_and_duty(void) {
    bench *b = powered();
    PUT(b, 0x00, 0x20);
    later(b, NH_MS);
    PUT(b, 0x06, 0x99, 0x01, 0xcc, 0x04);
    PUT(b, 0x0a, 0x00, 0x00, 0x99, 0x01);
    until(b, PIN_LED1, NH_HIGH);
    nh_time first = until(b, PIN_LED0, NH_HIGH), second = until(b, PIN_LED0, NH_LOW);
    nh_time third = until(b, PIN_LED0, NH_HIGH);
    CHECK(first > 505 * NH_US && first < 511 * NH_US);
    CHECK(second > 1013 * NH_US && second < 1018 * NH_US);
    CHECK(second + third > 5076 * NH_US && second + third < 5082 * NH_US);
    /* Off before on goes over the end of the cycle: 3277 + 4096 - 3686 counts are 4.57 ms. */
    PUT(b, 0x06, 0x66, 0x0e, 0xcd, 0x0c);
    later(b, 20 * NH_MS);
    until(b, PIN_LED0, NH_LOW);
    until(b, PIN_LED0, NH_HIGH);
    nh_time high = until(b, PIN_LED0, NH_LOW);
    CHECK(high > 4568 * NH_US && high < 4575 * NH_US);
    bench_free(b);
}

static void full_and_enabled(void) {
    bench *b = powered();
    PUT(b, 0x00, 0x20);
    later(b, NH_MS);
    PUT(b, 0x06, 0x00, 0x10, 0x00, 0x00);
    later(b, 20 * NH_MS);
    CHECK(bench_drives(b, PIN_LED0) == NH_HIGH);
    /* OE high: low, high, or let go. */
    bench_wire(b, PIN_OE, NH_HIGH);
    later(b, NH_US);
    CHECK(bench_drives(b, PIN_LED0) == NH_LOW);
    PUT(b, 0x01, 0x05);
    CHECK(bench_drives(b, PIN_LED0) == NH_HIGH && bench_drives(b, PIN_LED1) == NH_HIGH);
    PUT(b, 0x01, 0x06);
    CHECK(bench_drives(b, PIN_LED0) == NH_Z);
    bench_wire(b, PIN_OE, NH_LOW);
    later(b, NH_US);
    /* The other way round, and open drain. */
    PUT(b, 0x01, 0x14);
    CHECK(bench_drives(b, PIN_LED0) == NH_LOW && bench_drives(b, PIN_LED1) == NH_HIGH);
    PUT(b, 0x01, 0x10);
    CHECK(bench_drives(b, PIN_LED0) == NH_LOW && bench_drives(b, PIN_LED1) == NH_Z);
    /* Off wins over on. */
    PUT(b, 0x01, 0x04);
    PUT(b, 0xfd, 0x10);
    later(b, 20 * NH_MS);
    CHECK(get(b, 0x07) == 0x10 && get(b, 0x45) == 0x10);
    CHECK(bench_drives(b, PIN_LED0) == NH_LOW);
    bench_free(b);
}

static void sleep_and_restart(void) {
    bench *b = powered();
    PUT(b, 0x00, 0x20);
    later(b, NH_MS);
    PUT(b, 0x06, 0x00, 0x00, 0x00, 0x08);
    later(b, 20 * NH_MS);
    PUT(b, 0x00, 0x30);
    CHECK(get(b, 0x00) == 0xb0);
    PUT(b, 0x00, 0x20);
    later(b, 20 * NH_MS);
    CHECK(get(b, 0x00) == 0xa0 && bench_drives(b, PIN_LED0) == NH_LOW);
    PUT(b, 0x00, 0xa0);
    CHECK(get(b, 0x00) == 0x20);
    until(b, PIN_LED0, NH_HIGH);
    until(b, PIN_LED0, NH_LOW);
    bench_free(b);
}

int main(void) {
    at_first();
    delay_and_duty();
    full_and_enabled();
    sleep_and_restart();
    return 0;
}
