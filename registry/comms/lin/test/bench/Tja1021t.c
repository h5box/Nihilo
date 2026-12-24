/* TJA1021 against rev. 7 of its data sheet: figure 3, table 4, the times of table 8. */
#include "bench.h"

extern const nh_model tja1021;

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static bench *powered(void) {
    bench *b = bench_new(&tja1021, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VBAT, 12);
    bench_pull_up(b, PIN_RXD);
    bench_pull_up(b, PIN_LIN);
    bench_wire(b, PIN_WAKE_N, NH_HIGH);
    bench_wire(b, PIN_SLP_N, NH_LOW);
    bench_wire(b, PIN_TXD, NH_HIGH);
    bench_power(b, true);
    return b;
}

static void sleeps(bench *b) {
    bench_wire(b, PIN_SLP_N, NH_HIGH);
    later(b, 11 * NH_US);
    bench_wire(b, PIN_SLP_N, NH_LOW);
    later(b, 11 * NH_US);
    CHECK(bench_drives(b, PIN_INH) == NH_Z);
    CHECK_NEAR(bench_tuned(b, ELEM_SLAVE_OHMS), 160e3, 0);
    CHECK_NEAR(bench_load(b, PIN_VBAT), 7e-6, 0);
}

static void modes(void) {
    bench *b = powered();
    /* On, and silent. */
    CHECK(bench_drives(b, PIN_INH) == NH_HIGH);
    bench_wire(b, PIN_TXD, NH_LOW);
    later(b, 20 * NH_US);
    CHECK(bench_level(b, PIN_LIN));
    /* Two microseconds of SLP_N are too short, ten are enough; TXD has to be high once. */
    bench_wire(b, PIN_SLP_N, NH_HIGH);
    later(b, 2 * NH_US);
    bench_wire(b, PIN_SLP_N, NH_LOW);
    later(b, 10 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_VBAT), 450e-6, 0);
    bench_wire(b, PIN_SLP_N, NH_HIGH);
    later(b, 20 * NH_US);
    CHECK(bench_level(b, PIN_LIN));
    bench_wire(b, PIN_TXD, NH_HIGH);
    later(b, 10 * NH_US);
    bench_wire(b, PIN_TXD, NH_LOW);
    later(b, 6 * NH_US);
    CHECK(!bench_level(b, PIN_LIN));
    later(b, 6 * NH_US);
    CHECK(!bench_level(b, PIN_RXD));
    /* The wire comes free after 27 ms to 90 ms, and works again once TXD was high. */
    later(b, 27 * NH_MS);
    CHECK(!bench_level(b, PIN_LIN));
    later(b, 63 * NH_MS);
    CHECK(bench_level(b, PIN_LIN) && bench_level(b, PIN_RXD));
    bench_wire(b, PIN_TXD, NH_HIGH);
    later(b, 10 * NH_US);
    bench_wire(b, PIN_TXD, NH_LOW);
    later(b, 10 * NH_US);
    CHECK(!bench_level(b, PIN_LIN));
    bench_free(b);
}

static void woken(void) {
    bench *b = powered();
    sleeps(b);
    /* From the wire: 30 us are too short, and it counts when the low ends. */
    bench_wire(b, PIN_LIN, NH_LOW);
    later(b, 29 * NH_US);
    bench_wire(b, PIN_LIN, NH_Z);
    later(b, 200 * NH_US);
    CHECK(bench_drives(b, PIN_INH) == NH_Z);
    bench_wire(b, PIN_LIN, NH_LOW);
    later(b, 300 * NH_US);
    CHECK(bench_drives(b, PIN_INH) == NH_Z);
    bench_wire(b, PIN_LIN, NH_Z);
    later(b, 1 * NH_US);
    CHECK(bench_drives(b, PIN_INH) == NH_HIGH && !bench_level(b, PIN_RXD));
    CHECK_NEAR(bench_tuned(b, ELEM_LOCAL_CLOSED), 0, 0);
    CHECK_NEAR(bench_tuned(b, ELEM_SLAVE_OHMS), 30e3, 0);
    /* The request ends with the edge at SLP_N, before the mode changes. */
    bench_wire(b, PIN_SLP_N, NH_HIGH);
    later(b, 1 * NH_US);
    CHECK(bench_level(b, PIN_RXD));
    /* By the button, which TXD tells. */
    sleeps(b);
    bench_wire(b, PIN_WAKE_N, NH_LOW);
    later(b, 6 * NH_US);
    bench_wire(b, PIN_WAKE_N, NH_HIGH);
    later(b, 100 * NH_US);
    CHECK(bench_drives(b, PIN_INH) == NH_Z);
    bench_wire(b, PIN_WAKE_N, NH_LOW);
    later(b, 51 * NH_US);
    CHECK(bench_drives(b, PIN_INH) == NH_HIGH && !bench_level(b, PIN_RXD));
    CHECK_NEAR(bench_tuned(b, ELEM_LOCAL_CLOSED), 1, 0);
    bench_wire(b, PIN_SLP_N, NH_HIGH);
    later(b, 1 * NH_US);
    CHECK_NEAR(bench_tuned(b, ELEM_LOCAL_CLOSED), 0, 0);
    bench_free(b);
}

int main(void) {
    modes();
    woken();
    return 0;
}
