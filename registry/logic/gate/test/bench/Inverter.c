/* The model `gate` with one input: SN74LVC1G04. */
#include "bench.h"

extern const nh_model gate;

static bench *powered(void) {
    bench *b = bench_new(&gate, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_wire(b, PIN_A, NH_LOW);
    bench_power(b, true);
    return b;
}

static void input(bench *b, bool high, double volts) {
    bench_volts(b, PIN_A, volts);
    bench_wire(b, PIN_A, high ? NH_HIGH : NH_LOW);
}

/* 4.2 ns is the limit at 3.3 V and 50 pF. */
static void answers_after_its_delay(void) {
    bench *b = powered();
    CHECK(bench_drives(b, PIN_Y) == NH_HIGH);
    for (int i = 1; i <= 6; i++) {
        nh_time start = (nh_time)i * 10 * NH_US;
        bench_run(b, start);
        input(b, i % 2, i % 2 ? 3.3 : 0);
        bench_run(b, start + 4199);
        CHECK(bench_drives(b, PIN_Y) == (i % 2 ? NH_HIGH : NH_LOW));
        bench_run(b, start + 4200);
        CHECK(bench_drives(b, PIN_Y) == (i % 2 ? NH_LOW : NH_HIGH));
    }
    bench_free(b);
}

static void swallows_what_is_shorter(void) {
    bench *b = powered();
    const bench_edge *list;
    bench_run(b, NH_US);
    int before = bench_edges(b, &list);
    input(b, true, 3.3);
    bench_run(b, bench_now(b) + 4100);
    input(b, false, 0);
    bench_run(b, bench_now(b) + NH_US);
    CHECK(bench_edges(b, &list) == before + 2); /* those of A */
    input(b, true, 3.3);
    bench_run(b, bench_now(b) + 4300);
    input(b, false, 0);
    bench_run(b, bench_now(b) + NH_US);
    CHECK(bench_edges(b, &list) == before + 6);
    CHECK(list[before + 5].at - list[before + 3].at == 4300);
    bench_free(b);
}

/* 10 uA, and 500 uA more with an input 0.6 V below the supply. */
static void draws_more_when_the_input_is_only_half_high(void) {
    bench *b = powered();
    CHECK_NEAR(bench_load(b, PIN_VCC), 10e-6, 1e-9);
    input(b, true, 3.3);
    bench_run(b, 2 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_VCC), 10e-6, 1e-9);
    bench_volts(b, PIN_A, 2.7);
    bench_run(b, 20 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VCC), 510e-6, 1e-9);
    bench_volts(b, PIN_A, 3.0);
    bench_run(b, 40 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VCC), 260e-6, 1e-9);
    bench_volts(b, PIN_A, 5); /* it bears 5.5 V at any supply */
    bench_run(b, 60 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VCC), 10e-6, 1e-9);
    bench_free(b);
}

int main(void) {
    answers_after_its_delay();
    swallows_what_is_shorter();
    draws_more_when_the_input_is_only_half_high();
    return 0;
}
