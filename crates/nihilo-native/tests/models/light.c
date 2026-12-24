/* The light sensors against their documents: VEML7700 with the tables of Vishay's 84286 and
 * the example of 84323, LTR-303ALS-01 with the counts and times of Lite-On's sheet. */
#include "bench.h"

#include <string.h>

#ifdef VISHAY
extern const nh_model veml7700;
#define MODEL veml7700
enum { PINS = 4 };
#else
extern const nh_model ltr303;
#define MODEL ltr303
#ifdef PIN_INT
enum { PINS = 6 };
static const double START_MS = 100;
#else
enum { PINS = 4 }; /* the LTR-329ALS-01: no interrupt, and 1 s until it listens */
static const double START_MS = 1000;
#endif
#endif

static bench *supplied(double lux) {
    bench *b = bench_new(&MODEL, PINS);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_LIGHT, lux);
    bench_stimulus(b, STIM_DEVIATION, 0);
#ifdef VISHAY
    bench_stimulus(b, STIM_SLOWNESS, 0);
#else
    bench_param(b, PARAM_START_UP, START_MS / 1000);
#endif
#ifdef PIN_INT
    bench_pull_up(b, PIN_INT);
#endif
    bench_power(b, true);
    return b;
}
static void wait_ms(bench *b, double ms) {
    bench_run(b, bench_now(b) + (nh_time)(ms * NH_MS));
}
static void get_bytes(bench *b, uint8_t reg, uint8_t *v, int n) {
    CHECK(bench_i2c_write(b, PORT_I2C, &reg, 1, false) == 1 && bench_i2c_read(b, PORT_I2C, v, n) == n);
}

#ifdef VISHAY
enum { CONFIG, HIGH, LOW, SAVING, ALS, WHITE, FLAGS };

static unsigned get(bench *b, uint8_t reg) {
    uint8_t v[2];
    get_bytes(b, reg, v, 2);
    return (unsigned)(v[0] | v[1] << 8);
}
static void put(bench *b, int reg, unsigned value) {
    uint8_t v[] = {(uint8_t)reg, (uint8_t)value, (uint8_t)(value >> 8)};
    CHECK(bench_i2c_write(b, PORT_I2C, v, 3, true) == 3);
}

/* Lux for a count, and the light at which the counts end. */
static void counts_as_the_table_says(void) {
    static const double RESOLUTION[6][4] = {{0.0042, 0.0084, 0.0336, 0.0672}, {0.0084, 0.0168, 0.0672, 0.1344},
                                            {0.0168, 0.0336, 0.1344, 0.2688}, {0.0336, 0.0672, 0.2688, 0.5376},
                                            {0.0672, 0.1344, 0.5376, 1.0752}, {0.1344, 0.2688, 1.0752, 2.1504}};
    static const unsigned TIME[] = {3, 2, 1, 0, 8, 12}, GAIN[] = {1, 0, 3, 2};
    static const double MS[] = {800, 400, 200, 100, 50, 25};
    for (int t = 0; t < 6; t++)
        for (int g = 0; g < 4; g++) {
            bench *b = supplied(100.23 + 0.81488 - 0.0094 + 0.0001); /* the polynomial at 100 */
            put(b, CONFIG, GAIN[g] << 11 | TIME[t] << 6);
            wait_ms(b, 2.4 + MS[t]);
            CHECK(get(b, ALS) == 0);
            wait_ms(b, 0.2);
            CHECK_NEAR(get(b, ALS) * RESOLUTION[t][g], 100, 0.02 + RESOLUTION[t][g]);
            bench_stimulus(b, STIM_LIGHT, 1e6);
            wait_ms(b, 2 * MS[t]);
            /* 1e6 lx are 38 000 to the polynomial, which the longest range still counts */
            CHECK((get(b, ALS) == 65535 && get(b, WHITE) == 65535) == (RESOLUTION[t][g] < 0.58));
            bench_free(b);
        }
}

static void agrees_with_the_example(void) {
    bench *b = supplied(1658); /* "5581 ... = 1500 lx ... = 1658 lux" */
    put(b, CONFIG, 0x1800);
    wait_ms(b, 103);
    CHECK_NEAR(get(b, ALS), 5581, 2);
    bench_stimulus(b, STIM_DEVIATION, 1);
    wait_ms(b, 100);
    CHECK_NEAR(get(b, ALS), 5581 * 1.1, 3);
    bench_free(b);
}

static void sleeps(void) {
    bench *b = supplied(100);
    CHECK(get(b, CONFIG) == 1);
    wait_ms(b, 1000);
    CHECK(get(b, ALS) == 0);
    CHECK_NEAR(bench_load(b, PIN_VDD), 0.5e-6, 1e-9);
    put(b, SAVING, 0x03); /* mode 2, 1100 ms with 100 ms */
    put(b, CONFIG, 0x0800);
    CHECK_NEAR(bench_load(b, PIN_VDD), 5e-6, 1e-9);
    wait_ms(b, 103);
    unsigned before = get(b, ALS);
    CHECK(before > 2000);
    bench_stimulus(b, STIM_LIGHT, 0);
    wait_ms(b, 1098);
    CHECK(get(b, ALS) == before);
    wait_ms(b, 3);
    CHECK(get(b, ALS) == 0);
    put(b, CONFIG, 0x08c1); /* what was measured stays */
    wait_ms(b, 5000);
    CHECK(get(b, ALS) == 0);
    put(b, SAVING, 0);
    put(b, CONFIG, 0x08c0);
    wait_ms(b, 803);
    CHECK(get(b, ALS) == 3); /* dark offset */
    CHECK_NEAR(bench_load(b, PIN_VDD), 45e-6, 1e-9);
    bench_free(b);
}

static void flags_the_limits(void) {
    bench *b = supplied(100);
    put(b, HIGH, 2000);
    put(b, LOW, 100);
    put(b, CONFIG, 0x0812); /* twice in a row */
    wait_ms(b, 103);
    CHECK(get(b, FLAGS) == 0);
    wait_ms(b, 100);
    CHECK(get(b, FLAGS) == 0x4000 && get(b, FLAGS) == 0);
    bench_stimulus(b, STIM_LIGHT, 0);
    wait_ms(b, 200);
    CHECK(get(b, FLAGS) == 0x8000);
    bench_free(b);
}

int main(void) {
    counts_as_the_table_says();
    agrees_with_the_example();
    sleeps();
    flags_the_limits();
    return 0;
}

#else
enum { CONTROL = 0x80, RATE = 0x85, DATA = 0x88, STATUS = 0x8c, INTERRUPT = 0x8f, UPPER = 0x97, PERSIST = 0x9e };

static unsigned get(bench *b, int reg) {
    uint8_t v;
    get_bytes(b, (uint8_t)reg, &v, 1);
    return v;
}
static void put(bench *b, int reg, unsigned value) {
    uint8_t v[] = {(uint8_t)reg, (uint8_t)value};
    CHECK(bench_i2c_write(b, PORT_I2C, v, 2, true) == 2);
}
typedef struct {
    unsigned ch1, ch0;
} pair;
static pair data(bench *b) {
    uint8_t v[4];
    get_bytes(b, DATA, v, 4);
    return (pair){v[0] | (unsigned)v[1] << 8, v[2] | (unsigned)v[3] << 8};
}
static bench *started(double lux) {
    bench *b = supplied(lux);
    wait_ms(b, START_MS + 0.1);
    return b;
}

static void starts_as_the_table_says(void) {
    static const uint8_t ROWS[][2] = {{0x80, 0},    {0x85, 3},    {0x86, 0xa0}, {0x87, 5}, {0x88, 0},
                                      {0x89, 0},    {0x8a, 0},    {0x8b, 0},    {0x8c, 0}, {0x8f, 8},
                                      {0x97, 0xff}, {0x98, 0xff}, {0x99, 0},    {0x9a, 0}, {0x9e, 0}};
    bench *b = supplied(200);
    put(b, CONTROL, 1);
    wait_ms(b, START_MS - 1);
    put(b, CONTROL, 1);
    CHECK(get(b, CONTROL) == 0);
    for (int i = 0; i < (PINS == 6 ? 15 : 9); i++)
        CHECK(get(b, ROWS[i][0]) == ROWS[i][1]);
    CHECK(strstr(bench_log(b),
                 START_MS > 100 ? "0x80 was written in the first 1000 ms" : "0x80 was written in the first 100 ms"));
    CHECK_NEAR(bench_load(b, PIN_VDD), 5e-6, 1e-9);
    bench_free(b);
}

/* 200 lx, gain 96, 50 ms: 3250 to 6100 and 1050 to 1950 counts, 0 to 6 without light. */
static void counts_as_the_table_says(void) {
    for (int deviation = -1; deviation < 2; deviation++) {
        bench *b = started(200);
        bench_stimulus(b, STIM_DEVIATION, deviation);
        put(b, RATE, 0x09); /* 50 ms, every 100 ms */
        put(b, CONTROL, 0x1d);
        wait_ms(b, 59.9);
        CHECK(get(b, STATUS) == 0);
        wait_ms(b, 0.3);
        CHECK(get(b, STATUS) == 0x74);
        pair is = data(b);
        CHECK_NEAR(is.ch0, 4675 + deviation * 1425, 7);
        CHECK_NEAR(is.ch1, 1500 + deviation * 450, 7);
        double ratio = (double)is.ch1 / (is.ch0 + is.ch1);
        CHECK(ratio > 0.15 && ratio < 0.35);
        CHECK(get(b, STATUS) == 0x70);
        bench_stimulus(b, STIM_LIGHT, 0);
        wait_ms(b, 100);
        is = data(b);
        CHECK(is.ch0 <= 6 && is.ch1 <= 6);
        bench_free(b);
    }
}

static void measures_in_time(void) {
    bench *b = started(1000);
    put(b, RATE, 0x1b); /* "Int time = 400ms, Meas rate = 500ms" */
    put(b, CONTROL, 0x01);
    CHECK_NEAR(bench_load(b, PIN_VDD), 220e-6, 1e-9);
    wait_ms(b, 409);
    CHECK(!(get(b, STATUS) & 4));
    wait_ms(b, 2);
    CHECK(get(b, STATUS) & 4);
    pair four = data(b);
    wait_ms(b, 497);
    CHECK(!(get(b, STATUS) & 4));
    wait_ms(b, 2);
    CHECK(get(b, STATUS) & 4);
    /* "automatically reset to be equal to ALS Measurement Repeat Rate" */
    put(b, CONTROL, 0);
    put(b, RATE, 0x19); /* 400 ms, every 100 ms */
    put(b, CONTROL, 0x01);
    data(b);
    wait_ms(b, 111);
    CHECK_NEAR(data(b).ch0 * 4.0, four.ch0, 4);
    bench_free(b);
}

/* "all four ALS data registers are locked" from the first to the last byte. */
static void keeps_a_result_together(void) {
    bench *b = started(1000);
    put(b, RATE, 0x01);
    put(b, CONTROL, 0x01);
    wait_ms(b, 111);
    unsigned low = get(b, DATA);
    bench_stimulus(b, STIM_LIGHT, 9000);
    wait_ms(b, 100);
    unsigned one = low | get(b, DATA + 1) << 8, zero = get(b, DATA + 2);
    zero |= get(b, DATA + 3) << 8;
    CHECK_NEAR(one, 156, 1);
    CHECK_NEAR(zero, 487, 1);
    CHECK(get(b, STATUS) & 4);
    CHECK_NEAR(data(b).ch0, 4383, 2);
    bench_free(b);
}

#ifdef PIN_INT
static void interrupts_outside_the_limits(void) {
    for (int inverted = 0; inverted < 2; inverted++) {
        bench *b = started(1000);
        CHECK(bench_level(b, PIN_INT));
        put(b, UPPER, 1000 & 0xff);
        put(b, UPPER + 1, 1000 >> 8);
        put(b, PERSIST, 1);
        put(b, INTERRUPT, inverted ? 0x0e : 0x0a);
        put(b, RATE, 0x01);
        put(b, CONTROL, 0x01);
        wait_ms(b, 111);
        CHECK(bench_level(b, PIN_INT) == !inverted);
        bench_stimulus(b, STIM_LIGHT, 9000);
        wait_ms(b, 100);
        CHECK(bench_level(b, PIN_INT) == !inverted);
        wait_ms(b, 100);
        CHECK(bench_level(b, PIN_INT) == inverted && get(b, STATUS) & 8);
        bench_free(b);
    }
}

#endif

int main(void) {
    starts_as_the_table_says();
    counts_as_the_table_says();
    measures_in_time();
    keeps_a_result_together();
#ifdef PIN_INT
    interrupts_outside_the_limits();
#endif
    return 0;
}
#endif
