/* NE555 against SLFS022K, table 6-1: which input counts before which. */
#include "bench.h"

extern const nh_model ne555;

/* As parts of the supply of 6 V: TRIG is low below 2 V, THRES high from 4 V on. */
static void set(bench *b, bool reset, double trigger, double threshold) {
    bench_wire(b, PIN_RESET, reset ? NH_HIGH : NH_LOW);
    bench_volts(b, PIN_TRIG, trigger);
    bench_volts(b, PIN_THRES, threshold);
    bench_run(b, bench_now(b) + 10 * NH_US);
}

static bool high(bench *b) {
    bool lifts = bench_tuned(b, ELEM_LIFT_CLOSED) == 1;
    CHECK((bench_tuned(b, ELEM_EMPTY_CLOSED) == 1) == !lifts);
    CHECK(bench_drives(b, PIN_OUT) == (lifts ? NH_Z : NH_LOW));
    return lifts;
}

int main(void) {
    bench *b = bench_new(&ne555, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 6);
    bench_volts(b, PIN_CONT, 4);
    bench_volts(b, PIN_TRIG, 3);
    bench_volts(b, PIN_THRES, 3);
    bench_wire(b, PIN_RESET, NH_HIGH);
    bench_power(b, true);
    set(b, true, 3, 3);
    CHECK(!high(b));
    set(b, true, 1.9, 3);
    CHECK(high(b));
    set(b, true, 2.1, 3.9); /* as it was */
    CHECK(high(b));
    set(b, true, 2.1, 4.1);
    CHECK(!high(b));
    set(b, true, 2.1, 3.9);
    CHECK(!high(b));
    set(b, true, 1.9, 4.1);
    CHECK(high(b));
    set(b, false, 1.9, 3);
    CHECK(!high(b));
    /* CONT moves both levels. */
    bench_volts(b, PIN_CONT, 2);
    set(b, true, 1.1, 1.9);
    CHECK(!high(b));
    set(b, true, 0.9, 1.9);
    CHECK(high(b));
    set(b, true, 1.1, 2.1);
    CHECK(!high(b));
    bench_free(b);
    return 0;
}
