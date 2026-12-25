/* SP3222E/SP3232E rev. 1.0.3: the drivers are on after 100 us (page 9), both ways are upside down (figure 7), and
 * the receivers take 0.3 us (page 3). */
#include "bench.h"

extern const nh_model rs232;

static bench *chip(double first, double second) {
    bench *b = bench_new(&rs232, BENCH_PINS);
    bench_param(b, PARAM_SEND, 0.8e-6);
    bench_param(b, PARAM_RECEIVE, 0.3e-6);
    bench_param(b, PARAM_QUIET, 0.3e-3);
    bench_volts(b, PIN_C1N, first);
    bench_volts(b, PIN_C2N, second);
    bench_wire(b, PIN_T1IN, NH_HIGH);
    bench_wire(b, PIN_T2IN, NH_LOW);
    bench_power(b, true);
    return b;
}

int main(void) {
    bench *b = chip(1.81, 1.81);
    bench_run(b, 90 * NH_US);
    CHECK(bench_tuned(b, ELEM_UP_VOLTS) != 5.5);
    bench_run(b, 110 * NH_US);
    CHECK_NEAR(bench_tuned(b, ELEM_UP_VOLTS), 5.5, 0);
    CHECK_NEAR(bench_tuned(b, ELEM_DOWN_VOLTS), -5.5, 0);
    CHECK_NEAR(bench_tuned(b, ELEM_WANT1_VOLTS), -5.5, 0);
    CHECK_NEAR(bench_tuned(b, ELEM_WANT2_VOLTS), 5.5, 0);

    bench_wire(b, PIN_T1IN, NH_LOW);
    bench_run(b, 111 * NH_US);
    CHECK_NEAR(bench_tuned(b, ELEM_WANT1_VOLTS), 5.5, 0);
    CHECK(bench_drives(b, PIN_R1OUT) == NH_HIGH);
    bench_wire(b, PIN_R1IN, NH_HIGH);
    bench_run(b, 111 * NH_US + 200 * NH_NS);
    CHECK(bench_drives(b, PIN_R1OUT) == NH_HIGH);
    bench_run(b, 111 * NH_US + 400 * NH_NS);
    CHECK(bench_drives(b, PIN_R1OUT) == NH_LOW);
    CHECK(bench_faults(b) == 0);
    bench_free(b);

    /* 10 nF leave 0.74 V of the 2 V after 100 us. */
    b = chip(0.74, 1.81);
    bench_run(b, 1 * NH_MS);
    CHECK(bench_faults(b) == 1);
    CHECK(bench_tuned(b, ELEM_UP_VOLTS) != 5.5);
    bench_free(b);
    return 0;
}
