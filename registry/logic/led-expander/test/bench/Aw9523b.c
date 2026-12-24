/* AW9523B against V1.1.1: tables 1, 4, 10 and 13, and what ends an interrupt. */
#include "bench.h"

extern const nh_model aw9523b;

static bench *powered(void) {
    bench *b = bench_new(&aw9523b, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_wire(b, PIN_AD0, NH_HIGH);
    bench_wire(b, PIN_AD1, NH_HIGH);
    bench_wire(b, PIN_RSTN, NH_HIGH);
    bench_pull_up(b, PIN_INTN);
    bench_power(b, true);
    return b;
}
static void put(bench *b, uint8_t at, uint8_t value) {
    CHECK(bench_i2c_write(b, PORT_I2C, (const uint8_t[]){at, value}, 2, true) == 2);
}
static uint8_t get(bench *b, uint8_t at) {
    uint8_t in = 0;
    CHECK(bench_i2c_write(b, PORT_I2C, &at, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, &in, 1) == 1);
    return in;
}
static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

int main(void) {
    bench *b = powered();
    /* Both address pins high: port 1 high, port 0 open. */
    CHECK(get(b, 0x10) == 0x23 && get(b, 0x02) == 0xff && get(b, 0x12) == 0xff && get(b, 0x11) == 0);
    CHECK(bench_drives(b, PIN_P1_0) == NH_HIGH && bench_drives(b, PIN_P0_0) == NH_Z);
    put(b, 0x11, 0x10);
    CHECK(bench_drives(b, PIN_P0_0) == NH_HIGH);
    put(b, 0x02, 0xfe);
    CHECK(bench_drives(b, PIN_P0_0) == NH_LOW);
    /* 37 mA in 255 steps, and the four settings of the largest. */
    put(b, 0x13, 0xfe);
    put(b, 0x20, 255);
    CHECK(bench_drives(b, PIN_P1_0) == NH_Z);
    CHECK_NEAR(bench_tuned(b, ELEM_LED10_AMPS), 37e-3, 1e-6);
    put(b, 0x11, 0x13);
    CHECK_NEAR(bench_tuned(b, ELEM_LED10_AMPS), 37e-3 / 4, 1e-6);
    /* The dimmers of P0_7 and P1_4. */
    put(b, 0x11, 0x00);
    put(b, 0x12, 0x7f);
    put(b, 0x13, 0xef);
    put(b, 0x2b, 51);
    put(b, 0x2c, 102);
    CHECK_NEAR(bench_tuned(b, ELEM_LED07_AMPS), 7.4e-3, 1e-6);
    CHECK_NEAR(bench_tuned(b, ELEM_LED14_AMPS), 14.8e-3, 1e-6);
    /* An input of port 1 rings after 8 us; reading port 0 does not end it. */
    put(b, 0x13, 0xff);
    put(b, 0x05, 0x01);
    bench_wire(b, PIN_P1_0, NH_LOW);
    later(b, 20 * NH_US);
    get(b, 0x01);
    bench_wire(b, PIN_P1_0, NH_HIGH);
    later(b, 7 * NH_US);
    CHECK(bench_level(b, PIN_INTN));
    later(b, 2 * NH_US);
    CHECK(!bench_level(b, PIN_INTN));
    get(b, 0x00);
    CHECK(!bench_level(b, PIN_INTN));
    CHECK(get(b, 0x01) & 1);
    CHECK(bench_level(b, PIN_INTN));
    /* Masked. */
    put(b, 0x07, 0x01);
    bench_wire(b, PIN_P1_0, NH_LOW);
    later(b, 20 * NH_US);
    CHECK(bench_level(b, PIN_INTN));
    /* RSTN: 5 us do nothing, 25 us reset. */
    bench_wire(b, PIN_RSTN, NH_LOW);
    later(b, 5 * NH_US);
    bench_wire(b, PIN_RSTN, NH_HIGH);
    later(b, 50 * NH_US);
    CHECK(get(b, 0x07) == 0x01);
    bench_wire(b, PIN_RSTN, NH_LOW);
    later(b, 25 * NH_US);
    bench_wire(b, PIN_RSTN, NH_HIGH);
    later(b, NH_US);
    CHECK(get(b, 0x07) == 0x00);
    bench_free(b);
    return 0;
}
