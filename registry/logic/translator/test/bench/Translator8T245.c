/* SN74LVC8T245 against SCES584D: table 7-1 and the limits of tables 5.7 to 5.10. */
#include "bench.h"

extern const nh_model transceiver_model;

static const int as[] = {PIN_A1, PIN_A2, PIN_A3, PIN_A4, PIN_A5, PIN_A6, PIN_A7, PIN_A8};
static const int bs[] = {PIN_B1, PIN_B2, PIN_B3, PIN_B4, PIN_B5, PIN_B6, PIN_B7, PIN_B8};

static void set(bench *b, int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static bench *powered(double a, double b_volts, bool dir) {
    bench *b = bench_new(&transceiver_model, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCCA, a);
    bench_volts(b, PIN_VCCB, b_volts);
    set(b, PIN_OE, false);
    set(b, PIN_DIR, dir);
    bench_power(b, true);
    later(b, NH_US);
    return b;
}

static void all(bench *b, const int *from, const int *to) {
    for (int step = 0; step < 16; step++) {
        unsigned byte = step < 8 ? 1u << step : ~(1u << (step - 8));
        for (int i = 0; i < 8; i++)
            set(b, from[i], byte >> i & 1);
        later(b, NH_US);
        for (int i = 0; i < 8; i++) {
            CHECK(bench_drives(b, to[i]) == (byte >> i & 1 ? NH_HIGH : NH_LOW));
            CHECK(bench_drives(b, from[i]) == NH_Z);
        }
    }
}

static void none(bench *b) {
    for (int i = 0; i < 8; i++)
        CHECK(bench_drives(b, as[i]) == NH_Z && bench_drives(b, bs[i]) == NH_Z);
}

static void both_directions_and_none(void) {
    bench *b = powered(3.3, 5, true);
    all(b, as, bs);
    for (int i = 0; i < 8; i++)
        bench_wire(b, as[i], NH_Z);
    set(b, PIN_DIR, false);
    later(b, NH_US);
    all(b, bs, as);
    set(b, PIN_OE, true);
    later(b, NH_US);
    none(b);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* If one supply is missing, all outputs let go. */
static void needs_both_supplies(void) {
    bench *b = powered(3.3, 0, true);
    set(b, PIN_A1, true);
    later(b, NH_MS);
    none(b);
    bench_volts(b, PIN_VCCB, 5);
    later(b, NH_MS);
    CHECK(bench_drives(b, PIN_B1) == NH_HIGH && bench_drives(b, PIN_B2) == NH_LOW);
    CHECK_NEAR(bench_load(b, PIN_VCCB), 8e-6, 1e-9);
    bench_volts(b, PIN_VCCB, 0);
    later(b, 10 * NH_MS);
    none(b);
    CHECK_NEAR(bench_load(b, PIN_VCCB), 0, 1e-9);
    bench_free(b);
}

/* How long after a rising edge at `from` the output rises. */
static double measured(double a, double b_volts) {
    bench *b = powered(a, b_volts, true);
    nh_time start = bench_now(b);
    set(b, PIN_A1, true);
    while (bench_drives(b, PIN_B1) == NH_LOW)
        later(b, 10);
    double seconds = (double)(bench_now(b) - start) * 1e-12;
    bench_free(b);
    return seconds;
}

/* The limits of the tables for A to B, and what a formula of six numbers makes of them. */
static void delays(void) {
    static const double volts[] = {1.8, 2.5, 3.3, 5};
    static const double limits[4][4] = {
        {21.9, 9.2, 7.4, 7.1}, {21.4, 9, 6.2, 4.8}, {21.2, 8.8, 6.3, 4.4}, {21.4, 8.8, 6, 4.2}};
    for (int a = 0; a < 4; a++) {
        for (int b = 0; b < 4; b++)
            CHECK_NEAR(measured(volts[a], volts[b]) * 1e9, limits[a][b], 1.6);
    }
}

int main(void) {
    both_directions_and_none();
    needs_both_supplies();
    delays();
    return 0;
}
