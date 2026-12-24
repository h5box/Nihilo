/* TMP112 and TMP102 against the datasheets SBOS473L and SBOS397I: data format of the
 * tables 7-1 and 7-2, times of section 6.5, thermostat of section 7.5.4. */
#include "bench.h"

#include <string.h>

extern const nh_model tmp112;

#ifdef COARSE
static const double TYPICAL = 10, LONGEST = 15, WARM_ERROR = 2, HOT_ERROR = 3, FROM = -25, TO = 85, PER_VOLT = 0.5;
#else
static const double TYPICAL = 10.25, LONGEST = 11.25, WARM_ERROR = 0.5, HOT_ERROR = 1, FROM = 0, TO = 65,
                    PER_VOLT = 0.25;
#endif

enum { RESULT, CONFIG, LOW, HIGH };

static bench *supplied(double celsius) {
    bench *b = bench_new(&tmp112, 6);
    bench_pull_up(b, PIN_ALERT);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_SLOWNESS, 0);
    bench_param(b, PARAM_BEST, WARM_ERROR);
    bench_param(b, PARAM_BEST_FROM, FROM);
    bench_param(b, PARAM_BEST_TO, TO);
    bench_param(b, PARAM_WORST, HOT_ERROR);
    bench_param(b, PARAM_PER_VOLT, PER_VOLT);
    bench_param(b, PARAM_TYPICAL, TYPICAL * 1e-3);
    bench_param(b, PARAM_LONGEST, LONGEST * 1e-3);
    bench_power(b, true);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static unsigned get(bench *b, uint8_t reg) {
    uint8_t v[2];
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, v, 2) == 2);
    return (unsigned)(v[0] << 8 | v[1]);
}
static void put(bench *b, int reg, unsigned value) {
    uint8_t v[] = {(uint8_t)reg, (uint8_t)(value >> 8), (uint8_t)value};
    CHECK(bench_i2c_write(b, PORT_I2C, v, 3, true) == 3);
}

static void starts_as_the_tables_say(void) {
    bench *b = supplied(25);
    CHECK(get(b, CONFIG) == 0x60a0 && get(b, LOW) == 0x4b00 && get(b, HIGH) == 0x5000);
    wait_ms(b, TYPICAL - 0.5);
    CHECK(get(b, RESULT) == 0); /* "reads 0 C until the first conversion is complete" */
    wait_ms(b, 1);
    CHECK(get(b, RESULT) == 0x1900);
    bench_stimulus(b, STIM_TEMPERATURE, 50);
    wait_ms(b, 248);
    CHECK(get(b, RESULT) == 0x1900);
    wait_ms(b, 3);
    CHECK(get(b, RESULT) == 0x3200);
    bench_free(b);

    b = supplied(25);
    bench_stimulus(b, STIM_SLOWNESS, 1);
    put(b, CONFIG, 0x61a0);
    wait_ms(b, 20);
    put(b, CONFIG, 0xe1a0);
    wait_ms(b, LONGEST - 0.2);
    CHECK(!(get(b, CONFIG) & 0x8000));
    wait_ms(b, 0.4);
    CHECK(get(b, CONFIG) & 0x8000);
    bench_free(b);
}

static void sends_the_numbers_of_the_tables(void) {
    static const struct {
        double celsius;
        unsigned normal, extended;
    } ROWS[] = {{150, 0x7ff, 0x0960},      {128, 0x7ff, 0x0800},
                {127.9375, 0x7ff, 0x07ff}, {100, 0x640, 0x0640},
                {80, 0x500, 0x0500},       {75, 0x4b0, 0x04b0},
                {50, 0x320, 0x0320},       {25, 0x190, 0x0190},
                {0.25, 0x004, 0x004},      {0, 0, 0},
                {-0.25, 0xffc, 0x1ffc},    {-25, 0xe70, 0x1e70},
                {-55, 0xc90, 0x1c90}};
    for (int i = 0; i < 13; i++) {
        bench *b = supplied(ROWS[i].celsius);
        wait_ms(b, 12);
        CHECK(get(b, RESULT) == ROWS[i].normal << 4);
        put(b, CONFIG, 0x60b0);
        wait_ms(b, 251);
        CHECK(get(b, RESULT) == (ROWS[i].extended << 3 | 1));
        bench_free(b);
    }
}

static void is_as_wrong_as_allowed(void) {
    static const double at[] = {25, 100};
    for (int hot = 0; hot < 2; hot++)
        for (int sign = -1; sign < 2; sign += 2) {
            bench *b = supplied(at[hot]);
            bench_stimulus(b, STIM_DEVIATION, sign);
            wait_ms(b, 12);
            CHECK_NEAR((int16_t)get(b, RESULT) / 256.0, at[hot] + sign * (hot ? HOT_ERROR : WARM_ERROR), 0.032);
            bench_free(b);
        }
}

static void converts_once_when_asked(void) {
    bench *b = supplied(25);
    put(b, CONFIG, 0xe1a0); /* shutdown and one shot at the same time */
    CHECK(strstr(bench_log(b), "before the shutdown"));
    wait_ms(b, 12);
    CHECK(get(b, RESULT) == 0x1900); /* the one that ran is finished */
    CHECK(get(b, CONFIG) == 0xe1a0);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.15e-6, 1e-9);
    bench_stimulus(b, STIM_TEMPERATURE, 50);
    wait_ms(b, 1000);
    CHECK(get(b, RESULT) == 0x1900);
    /* One byte is enough: "All registers are updated byte by byte". */
    static const uint8_t one[] = {CONFIG, 0xe1};
    CHECK(bench_i2c_write(b, PORT_I2C, one, 2, true) == 2);
    CHECK(get(b, CONFIG) == 0x61a0);
    CHECK_NEAR(bench_load(b, PIN_VDD), 55e-6, 1e-9);
    wait_ms(b, 12);
    CHECK(get(b, CONFIG) == 0xe1a0 && get(b, RESULT) == 0x3200);
    bench_free(b);
}

static bool low(bench *b) {
    return !bench_level(b, PIN_ALERT);
}
static void at(bench *b, double celsius) {
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    wait_ms(b, 250);
}

static void watches_the_limits(void) {
    for (int inverted = 0; inverted < 2; inverted++) {
        bench *b = supplied(25);
        put(b, CONFIG, inverted ? 0x64a0 : 0x60a0);
        wait_ms(b, 12);
        CHECK(low(b) == inverted && (get(b, CONFIG) & 0x20 ? 0 : 1) == inverted);
        at(b, 79.9);
        CHECK(low(b) == inverted);
        at(b, 80);
        CHECK(low(b) != inverted && (get(b, CONFIG) & 0x20 ? 0 : 1) != inverted);
        at(b, 75);
        CHECK(low(b) != inverted);
        at(b, 74.9);
        CHECK(low(b) == inverted);
        bench_free(b);
    }
    /* Two in a row. */
    bench *b = supplied(25);
    put(b, CONFIG, 0x68a0);
    wait_ms(b, 12);
    at(b, 90);
    CHECK(!low(b));
    at(b, 25);
    at(b, 90);
    CHECK(!low(b));
    at(b, 90);
    CHECK(low(b));
    bench_free(b);
}

static void interrupts_once(void) {
    bench *b = supplied(25);
    put(b, CONFIG, 0x62a0);
    wait_ms(b, 12);
    at(b, 90);
    CHECK(low(b));
    get(b, LOW); /* "a read operation of any register" */
    CHECK(!low(b));
    at(b, 91);
    CHECK(!low(b));
    at(b, 30);
    CHECK(low(b));
    get(b, RESULT);
    at(b, 29);
    CHECK(!low(b));
    static const uint8_t reset = 0x06;
    put(b, HIGH, 0x1000);
    CHECK(bench_i2c_general(b, PORT_I2C, reset));
    CHECK(get(b, HIGH) == 0x5000 && get(b, CONFIG) == 0x60a0);
    bench_free(b);
}

int main(void) {
    starts_as_the_tables_say();
    sends_the_numbers_of_the_tables();
    is_as_wrong_as_allowed();
    converts_once_when_asked();
    watches_the_limits();
    interrupts_once();
    return 0;
}
