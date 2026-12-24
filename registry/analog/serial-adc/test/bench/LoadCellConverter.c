/* The model for the HX711 against its datasheet: table 2, table 3, figures 2 and 3. */
#include "bench.h"

#include <string.h>

extern const nh_model bridge_adc;

/* 2.5 V in the middle and `millivolts` across channel A, a quarter of that across B. */
static bench *powered(bool fast, double millivolts) {
    bench *b = bench_new(&bridge_adc, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_DVDD, 5);
    bench_volts(b, PIN_AVDD, 5);
    bench_volts(b, PIN_INPA, 2.5 + millivolts / 2e3);
    bench_volts(b, PIN_INNA, 2.5 - millivolts / 2e3);
    bench_volts(b, PIN_INPB, 2.5 + millivolts / 8e3);
    bench_volts(b, PIN_INNB, 2.5 - millivolts / 8e3);
    bench_wire(b, PIN_RATE, fast ? NH_HIGH : NH_LOW);
    bench_wire(b, PIN_PD_SCK, NH_LOW);
    bench_power(b, true);
    return b;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static bool pulse(bench *b) {
    bench_wire(b, PIN_PD_SCK, NH_HIGH);
    later(b, NH_US);
    bool bit = bench_drives(b, PIN_DOUT) == NH_HIGH;
    bench_wire(b, PIN_PD_SCK, NH_LOW);
    later(b, NH_US);
    return bit;
}

/* Waits for the result and reads it. Returns how long it took. */
static nh_time read(bench *b, int pulses, int32_t *value) {
    nh_time start = bench_now(b);
    while (bench_drives(b, PIN_DOUT) != NH_LOW) {
        CHECK(bench_now(b) - start < NH_S);
        later(b, 10 * NH_US);
    }
    nh_time took = bench_now(b) - start;
    uint32_t bits = 0;
    for (int i = 0; i < 24; i++)
        bits = bits << 1 | pulse(b);
    for (int i = 24; i < pulses; i++)
        CHECK(pulse(b));
    *value = (int32_t)(bits << 8) >> 8;
    return took;
}

#define NEAR_TIME(t, ms) CHECK_NEAR((double)(t) / 1e9, ms, 0.2)

static void settles_and_repeats(void) {
    for (int fast = 0; fast <= 1; fast++) {
        bench *b = powered(fast, 10);
        int32_t v;
        double period = fast ? 12.5 : 100;
        nh_time took = read(b, 25, &v);
        NEAR_TIME(took, 4 * period); /* 400 ms and 50 ms */
        took = read(b, 25, &v);
        NEAR_TIME(took, period);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* +-20 mV, +-80 mV and +-40 mV are full scale with 5 V: 10 mV are 51.2 %, 6.4 % and 25.6 %. */
static void inputs_and_gains(void) {
    bench *b = powered(true, 10);
    int32_t v;
    const double full = 8388608;
    read(b, 26, &v);
    CHECK_NEAR(v / full, 0.512, 1e-4);
    nh_time took = read(b, 27, &v);
    CHECK_NEAR(v / full, 0.032, 1e-4);
    NEAR_TIME(took, 62.5); /* the period that began, and four more */
    took = read(b, 27, &v);
    CHECK_NEAR(v / full, 0.256, 1e-4);
    took = read(b, 25, &v);
    CHECK_NEAR(v / full, 0.256, 1e-4);
    NEAR_TIME(took, 12.5);
    read(b, 25, &v);
    CHECK_NEAR(v / full, 0.512, 1e-4);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void ends_of_the_range(void) {
    int32_t v;
    bench *b = powered(true, 25);
    read(b, 25, &v);
    CHECK(v == 0x7fffff);
    bench_free(b);
    b = powered(true, -25);
    read(b, 25, &v);
    CHECK(v == -0x800000);
    bench_free(b);
    b = powered(true, -10);
    read(b, 25, &v);
    CHECK_NEAR(v / 8388608.0, -0.512, 1e-4);
    bench_free(b);
}

/* 50 nV and 90 nV effective; one step is 2.33 nV at 5 V. */
static void is_as_noisy_as_promised(void) {
    for (int fast = 0; fast <= 1; fast++) {
        bench *b = powered(fast, 0);
        double sum = 0, squares = 0;
        for (int i = 0; i < 1000; i++) {
            int32_t v;
            read(b, 25, &v);
            sum += v;
            squares += (double)v * v;
        }
        double want = (fast ? 90e-9 : 50e-9) * 128 / 2.5 * 8388608;
        CHECK_NEAR(squares / 1000, want * want, 0.15 * want * want);
        CHECK_NEAR(sum / 1000, 0, want * 0.12);
        bench_free(b);
    }
}

static void sleeps_and_starts_again(void) {
    bench *b = powered(true, 10);
    int32_t v;
    CHECK_NEAR(bench_load(b, PIN_AVDD), 1.4e-3, 1e-9);
    CHECK_NEAR(bench_load(b, PIN_DVDD), 100e-6, 1e-9);
    read(b, 27, &v);
    bench_wire(b, PIN_PD_SCK, NH_HIGH);
    later(b, 59 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_DVDD), 100e-6, 1e-9);
    later(b, 2 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_AVDD) + bench_load(b, PIN_DVDD), 0.5e-6, 1e-12);
    later(b, 100 * NH_MS);
    CHECK(bench_drives(b, PIN_DOUT) == NH_HIGH);
    bench_wire(b, PIN_PD_SCK, NH_LOW);
    nh_time took = read(b, 25, &v);
    NEAR_TIME(took, 50);
    CHECK_NEAR(v / 8388608.0, 0.512, 1e-4); /* a gain of 128 again */
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void refuses_mistakes(void) {
    int32_t v;
    bench *b = powered(true, 10);
    later(b, 10 * NH_MS);
    pulse(b);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "no result is there yet"));
    bench_free(b);

    b = powered(true, 10);
    read(b, 24, &v); /* one pulse is missing: DOUT may stay low and look like the next result */
    later(b, 13 * NH_MS);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "24 of 25"));
    bench_free(b);

    b = powered(true, 10);
    read(b, 28, &v);
    CHECK(bench_faults(b) == 1);
    bench_free(b);

    b = powered(true, 10);
    bench_volts(b, PIN_AVDD, 0);
    later(b, 60 * NH_MS);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "AVDD"));
    bench_free(b);

    b = powered(true, 10);
    bench_volts(b, PIN_INPA, 0.5);
    bench_volts(b, PIN_INNA, 0.5);
    later(b, 60 * NH_MS);
    CHECK(bench_faults(b) == 1 && strstr(bench_log(b), "0.50 V"));
    bench_free(b);
}

int main(void) {
    settles_and_repeats();
    inputs_and_gains();
    ends_of_the_range();
    is_as_noisy_as_promised();
    sleeps_and_starts_again();
    refuses_mistakes();
    return 0;
}
