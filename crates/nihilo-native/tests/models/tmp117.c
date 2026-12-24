/* TMP117 against the datasheet SNOSD82D: data format of table 7-1, times of section 6.5
 * and table 7-7, the flags and the pin of section 7.4.4, the EEPROM of section 7.5.1. */
#include "bench.h"

#include <string.h>

extern const nh_model tmp117;

enum { RESULT, CONFIG, HIGH, LOW, UNLOCK, OFFSET = 7, ID = 15 };

static bench *supplied(double celsius) {
    bench *b = bench_new(&tmp117, 6);
    bench_pull_up(b, PIN_ALERT);
    bench_volts(b, PIN_VDD, 3.3);
    bench_stimulus(b, STIM_TEMPERATURE, celsius);
    bench_stimulus(b, STIM_DEVIATION, 0);
    bench_stimulus(b, STIM_NOISE, 0);
    bench_stimulus(b, STIM_SLOWNESS, 0);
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

static void starts_as_the_table_says(void) {
    bench *b = supplied(25);
    CHECK(get(b, CONFIG) == 0x1220 && get(b, UNLOCK) == 0x4000); /* it loads its EEPROM */
    put(b, HIGH, 0x1234);
    wait_ms(b, 1.6);
    CHECK(get(b, RESULT) == 0x8000 && get(b, CONFIG) == 0x0220 && get(b, UNLOCK) == 0);
    CHECK(get(b, HIGH) == 0x6000 && get(b, LOW) == 0x8000 && get(b, OFFSET) == 0 && get(b, ID) == 0x0117);
    CHECK(strstr(bench_log(b), "ignored"));
    wait_ms(b, 124.1 - 0.3); /* eight conversions of 15.5 ms */
    CHECK(get(b, RESULT) == 0x8000);
    wait_ms(b, 0.3);
    CHECK(get(b, CONFIG) == 0x2220 && get(b, CONFIG) == 0x0220 && get(b, RESULT) == 0x0c80);
    bench_free(b);
}

static void sends_the_numbers_of_the_table(void) {
    static const struct {
        double celsius;
        unsigned bits;
    } ROWS[] = {{-25, 0xf380}, {-0.125, 0xfff0}, {-0.0078125, 0xffff}, {0, 0},       {0.0078125, 1},
                {0.125, 0x10}, {1, 0x80},        {25, 0x0c80},         {100, 0x3200}};
    for (int i = 0; i < 9; i++) {
        bench *b = supplied(ROWS[i].celsius);
        wait_ms(b, 126);
        CHECK(get(b, RESULT) == ROWS[i].bits);
        bench_free(b);
    }
}

/* Milliseconds between two results. */
static double period(bench *b) {
    double at[2];
    for (int i = 0; i < 2; i++) {
        get(b, CONFIG);
        while (!(get(b, CONFIG) & 0x2000))
            wait_ms(b, 0.25);
        at[i] = (double)bench_now(b) / NH_MS;
    }
    return at[1] - at[0];
}
static void keeps_the_times_of_table_7_7(void) {
    static const double MS[8][4] = {{15.5, 125, 500, 1000},   {125, 125, 500, 1000},       {250, 250, 500, 1000},
                                    {500, 500, 500, 1000},    {1000, 1000, 1000, 1000},    {4000, 4000, 4000, 4000},
                                    {8000, 8000, 8000, 8000}, {16000, 16000, 16000, 16000}};
    bench *b = supplied(25);
    wait_ms(b, 2);
    for (unsigned conv = 0; conv < 8; conv++)
        for (unsigned avg = 0; avg < 4; avg++) {
            put(b, CONFIG, conv << 7 | avg << 5);
            /* the table rounds 32 times 15.5 ms to 500, and 64 times to a second */
            CHECK_NEAR(period(b), MS[conv][avg], MS[conv][avg] * 0.01 + 0.3);
        }
    bench_free(b);
}

static void measures_once(void) {
    bench *b = supplied(25);
    wait_ms(b, 2);
    put(b, CONFIG, 0x0400);
    bench_stimulus(b, STIM_TEMPERATURE, 30);
    wait_ms(b, 2000);
    CHECK(get(b, RESULT) == 0x8000 && bench_load(b, PIN_VDD) < 0.5e-6);
    put(b, CONFIG, 0x0c00);
    CHECK(bench_load(b, PIN_VDD) > 100e-6);
    wait_ms(b, 15.4);
    CHECK(get(b, RESULT) == 0x8000 && (get(b, CONFIG) & 0x0c00) == 0x0c00);
    wait_ms(b, 0.2);
    CHECK(get(b, CONFIG) == 0x2400 && get(b, RESULT) == 30 * 128);
    CHECK(bench_load(b, PIN_VDD) < 0.5e-6);
    /* The longest conversion of the datasheet. */
    bench_stimulus(b, STIM_SLOWNESS, 1);
    put(b, CONFIG, 0x0c20);
    wait_ms(b, 139.9);
    CHECK(!(get(b, CONFIG) & 0x2000));
    wait_ms(b, 0.2);
    CHECK(get(b, CONFIG) & 0x2000);
    /* 10 is another way to write 00. */
    put(b, CONFIG, 0x0820);
    CHECK(get(b, CONFIG) == 0x0020);
    bench_free(b);
}

/* Equation 1 with the figures of section 6.5: 3.5 uA alone, 16 uA with eight. */
static void draws_what_the_datasheet_says(void) {
    static const struct {
        unsigned config;
        double microamps;
    } ROWS[] = {{0x0200, 3.5}, {0x0220, 16}};
    for (int i = 0; i < 2; i++) {
        bench *b = supplied(25);
        wait_ms(b, 2);
        put(b, CONFIG, ROWS[i].config);
        double sum = 0;
        for (int ms = 0; ms < 4000; ms++) {
            sum += bench_load(b, PIN_VDD) * 1e6 / 4000;
            wait_ms(b, 1);
        }
        /* The sum of its own typical values is 18 with eight, the table says 16. */
        CHECK_NEAR(sum, ROWS[i].microamps, 2.1);
        bench_free(b);
    }
}

static void warns_outside_the_window(void) {
    bench *b = supplied(25);
    wait_ms(b, 2);
    put(b, HIGH, 30 * 128);
    put(b, LOW, 20 * 128);
    put(b, CONFIG, 0x0000);
    wait_ms(b, 100);
    CHECK(bench_level(b, PIN_ALERT) && !(get(b, CONFIG) & 0xc000));
    bench_stimulus(b, STIM_TEMPERATURE, 31);
    wait_ms(b, 32);
    CHECK(!bench_level(b, PIN_ALERT));
    bench_stimulus(b, STIM_TEMPERATURE, 25);
    wait_ms(b, 32);
    CHECK(!bench_level(b, PIN_ALERT)); /* until somebody has read it */
    CHECK((get(b, CONFIG) & 0xc000) == 0x8000 && bench_level(b, PIN_ALERT));
    CHECK(!(get(b, CONFIG) & 0xc000));
    bench_stimulus(b, STIM_TEMPERATURE, 19);
    wait_ms(b, 32);
    CHECK((get(b, CONFIG) & 0xc000) == 0x4000);
    bench_free(b);
}

static void switches_a_heater(void) {
    bench *b = supplied(25);
    wait_ms(b, 2);
    put(b, HIGH, 30 * 128);
    put(b, LOW, 20 * 128);
    put(b, CONFIG, 0x0018); /* therm mode, active high */
    static const struct {
        double celsius;
        bool high;
    } STEPS[] = {{25, false}, {31, true}, {25, true}, {21, true}, {19, false}, {25, false}};
    for (int i = 0; i < 6; i++) {
        bench_stimulus(b, STIM_TEMPERATURE, STEPS[i].celsius);
        wait_ms(b, 32);
        CHECK(bench_level(b, PIN_ALERT) == STEPS[i].high);
        CHECK((get(b, CONFIG) & 0xc000) == (STEPS[i].high ? 0x8000u : 0));
        CHECK(bench_level(b, PIN_ALERT) == STEPS[i].high); /* reading does not matter */
    }
    bench_free(b);
}

static void shows_that_a_result_is_there(void) {
    bench *b = supplied(25);
    wait_ms(b, 2);
    put(b, CONFIG, 0x0c04);
    CHECK(bench_level(b, PIN_ALERT));
    wait_ms(b, 16);
    CHECK(!bench_level(b, PIN_ALERT));
    get(b, RESULT);
    CHECK(bench_level(b, PIN_ALERT));
    bench_free(b);
}

static void adds_the_offset(void) {
    bench *b = supplied(25);
    wait_ms(b, 2);
    put(b, OFFSET, 0xff80); /* one degree less */
    put(b, CONFIG, 0x0c00);
    wait_ms(b, 16);
    CHECK(get(b, RESULT) == 24 * 128);
    put(b, OFFSET, 0x7fff); /* cannot be shown */
    put(b, CONFIG, 0x0c00);
    wait_ms(b, 16);
    CHECK(get(b, RESULT) == 0x7fff);
    bench_free(b);
}

static void remembers_what_is_programmed(void) {
    bench *b = supplied(25);
    wait_ms(b, 2);
    put(b, CONFIG, 0x0400);
    put(b, HIGH, 0x1111); /* locked: only until the next reset */
    put(b, UNLOCK, 0x8000);
    put(b, LOW, 0x2222);
    CHECK(get(b, UNLOCK) == 0xc000);
    wait_ms(b, 6.9);
    CHECK(get(b, CONFIG) & 0x1000);
    wait_ms(b, 0.2);
    CHECK(get(b, UNLOCK) == 0x8000);
    CHECK(bench_i2c_general(b, PORT_I2C, 0x06) && !bench_i2c_general(b, PORT_I2C, 0x04));
    wait_ms(b, 1.6);
    CHECK(get(b, HIGH) == 0x6000 && get(b, LOW) == 0x2222 && get(b, UNLOCK) == 0 && get(b, CONFIG) == 0x0220);
    CHECK(bench_faults(b) == 0);
    /* A second write before the first is done. */
    put(b, UNLOCK, 0x8000);
    put(b, HIGH, 1);
    put(b, LOW, 1);
    CHECK(bench_faults(b) == 1);
    put(b, CONFIG, 0x0002); /* soft reset, 2 ms */
    CHECK(get(b, CONFIG) == 0x1220);
    wait_ms(b, 2.1);
    CHECK(get(b, CONFIG) == 0x0220 && get(b, HIGH) == 1 && get(b, LOW) == 0x2222);
    bench_free(b);
}

/* Section 6.5: 0.1 C between -20 C and 50 C, 0.3 C at the ends. */
static void is_as_wrong_as_allowed(void) {
    static const double ROWS[][2] = {{25, 0.1}, {-40, 0.15}, {90, 0.2}, {-55, 0.25}, {150, 0.3}};
    for (int i = 0; i < 5; i++)
        for (int sign = -1; sign < 2; sign += 2) {
            bench *b = supplied(ROWS[i][0]);
            bench_stimulus(b, STIM_DEVIATION, sign);
            wait_ms(b, 126);
            CHECK_NEAR((int16_t)get(b, RESULT) / 128.0, ROWS[i][0] + sign * ROWS[i][1], 0.004);
            bench_free(b);
        }
}

static void is_not_at_another_address(void) {
    bench *b = bench_new(&tmp117, 6);
    bench_wire(b, PIN_ADD0, NH_HIGH);
    bench_power(b, true);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "0x49"));
    bench_free(b);
}

int main(void) {
    starts_as_the_table_says();
    sends_the_numbers_of_the_table();
    keeps_the_times_of_table_7_7();
    measures_once();
    draws_what_the_datasheet_says();
    warns_outside_the_window();
    switches_a_heater();
    shows_that_a_result_is_there();
    adds_the_offset();
    remembers_what_is_programmed();
    is_as_wrong_as_allowed();
    is_not_at_another_address();
    return 0;
}
