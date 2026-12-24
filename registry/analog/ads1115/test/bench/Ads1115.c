/* ADS1115 against SBAS444E: registers, time of a conversion, comparator, conversion-ready. */
#include "bench.h"

extern const nh_model ads1115;

enum { CONVERSION, CONFIG, LOW_LIMIT, HIGH_LIMIT };

static bench *powered(void) {
    bench *b = bench_new(&ads1115, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, 3.3);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static void put(bench *b, uint8_t where, unsigned what) {
    uint8_t out[3] = {where, (uint8_t)(what >> 8), (uint8_t)what};
    CHECK(bench_i2c_write(b, PORT_I2C, out, 3, true) == 3);
}

static int get(bench *b, uint8_t where) {
    uint8_t in[2] = {0, 0};
    CHECK(bench_i2c_write(b, PORT_I2C, &where, 1, false) == 1);
    CHECK(bench_i2c_read(b, PORT_I2C, in, 2) == 2);
    return in[0] << 8 | in[1];
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static void as_after_power_up(void) {
    bench *b = powered();
    CHECK(get(b, CONVERSION) == 0 && get(b, CONFIG) == 0x8583);
    CHECK(get(b, LOW_LIMIT) == 0x8000 && get(b, HIGH_LIMIT) == 0x7fff);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.5e-6, 1e-9);
    put(b, CONFIG, 0x4283);
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06));
    CHECK(get(b, CONFIG) == 0x8583);
    bench_free(b);
}

/* 0.512 V of 2.048 V is a quarter of 32768; at 8 a second it takes 125 ms and 25 us of waking. */
static void one_conversion(void) {
    bench *b = powered();
    bench_volts(b, PIN_AIN1, 0.512);
    put(b, CONFIG, 0xd503);
    CHECK(get(b, CONFIG) == 0x5503);
    CHECK_NEAR(bench_load(b, PIN_VDD), 150e-6, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_IN1_OHMS), 6e6 * 4.9e6 / (6e6 + 4.9e6), 1);
    later(b, 125 * NH_MS);
    CHECK(get(b, CONFIG) == 0x5503 && get(b, CONVERSION) == 0);
    later(b, 30 * NH_US);
    CHECK(get(b, CONFIG) == 0xd503 && get(b, CONVERSION) == 8192);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.5e-6, 1e-9);
    CHECK_NEAR(bench_tuned(b, ELEM_IN1_OHMS), 100e6, 1);
    /* Input 0 against input 1, below: a negative number, down to the end of the scale. */
    put(b, CONFIG, 0x85e3);
    later(b, 2 * NH_MS);
    CHECK((int16_t)get(b, CONVERSION) == -8192);
    put(b, CONFIG, 0x8be3);
    later(b, 2 * NH_MS);
    CHECK((int16_t)get(b, CONVERSION) == -32768);
    bench_free(b);
}

/* Traditional: low above the upper limit, let go below the lower one. Two in a row are asked for. */
static void comparator(void) {
    bench *b = powered();
    put(b, LOW_LIMIT, 8000);
    put(b, HIGH_LIMIT, 16000);
    bench_volts(b, PIN_AIN0, 0.75); /* 12000 */
    put(b, CONFIG, 0x44e1);         /* all the time, 860 a second */
    later(b, 5 * NH_MS);
    CHECK(get(b, CONVERSION) == 12000 && bench_drives(b, PIN_ALERT) == NH_Z);
    bench_volts(b, PIN_AIN0, 1.5);
    later(b, 1300 * NH_US); /* one that is wholly above has not been twice */
    CHECK(bench_drives(b, PIN_ALERT) == NH_Z);
    later(b, 2500 * NH_US);
    CHECK(bench_drives(b, PIN_ALERT) == NH_LOW);
    bench_volts(b, PIN_AIN0, 0.75);
    later(b, 5 * NH_MS);
    CHECK(bench_drives(b, PIN_ALERT) == NH_LOW);
    bench_volts(b, PIN_AIN0, 0.25);
    later(b, 5 * NH_MS);
    CHECK(bench_drives(b, PIN_ALERT) == NH_Z);
    /* A window that latches: reading the result lets go. */
    put(b, CONFIG, 0x44f4);
    later(b, 5 * NH_MS);
    CHECK(bench_drives(b, PIN_ALERT) == NH_LOW);
    bench_volts(b, PIN_AIN0, 0.75);
    later(b, 5 * NH_MS);
    CHECK(bench_drives(b, PIN_ALERT) == NH_LOW);
    CHECK(get(b, CONVERSION) == 12000 && bench_drives(b, PIN_ALERT) == NH_Z);
    bench_free(b);
}

/* Upper limit below zero, lower one not: the pin tells that a result is there, for 8 us. */
static void ready(void) {
    bench *b = powered();
    const bench_edge *edges;
    bench_pull_up(b, PIN_ALERT);
    put(b, LOW_LIMIT, 0);
    put(b, HIGH_LIMIT, 0x8000);
    put(b, CONFIG, 0x44e0);
    later(b, 10 * NH_MS);
    int n = bench_edges(b, &edges), lows = 0;
    nh_time fell = 0, last = 0;
    for (int i = 0; i < n; i++) {
        if (edges[i].pin != PIN_ALERT)
            continue;
        if (!edges[i].high) {
            if (lows++)
                CHECK_NEAR((double)(edges[i].at - last), 1e12 / 860, 1e6);
            fell = last = edges[i].at;
        } else if (lows) {
            CHECK(edges[i].at - fell == 8 * NH_US);
        }
    }
    CHECK(lows == 8);
    bench_free(b);
}

int main(void) {
    as_after_power_up();
    one_conversion();
    comparator();
    ready();
    return 0;
}
