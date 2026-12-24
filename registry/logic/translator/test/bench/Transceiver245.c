/* 74HC245 against 74HC_HCT245 rev. 6: table 3 and the typical delays of table 7. */
#include "bench.h"

extern const nh_model transceiver_model;

static void set(bench *b, int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
}

/* The output has `before` until `ns` have passed, give or take one. */
static void after(bench *b, double ns, int pin, nh_out before, nh_out then) {
    nh_time start = bench_now(b);
    bench_run(b, start + (nh_time)((ns - 1.1) * 1000));
    CHECK(bench_drives(b, pin) == before);
    bench_run(b, start + (nh_time)((ns + 1.1) * 1000));
    CHECK(bench_drives(b, pin) == then);
}

static void delays(double volts, double through, double on, double off) {
    bench *b = bench_new(&transceiver_model, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, volts);
    set(b, PIN_DIR, true);
    set(b, PIN_OE, true);
    set(b, PIN_A7, true);
    bench_power(b, true);
    CHECK(bench_drives(b, PIN_B7) == NH_Z);
    set(b, PIN_OE, false);
    after(b, on, PIN_B7, NH_Z, NH_HIGH);
    set(b, PIN_A7, false);
    after(b, through, PIN_B7, NH_HIGH, NH_LOW);
    CHECK(bench_drives(b, PIN_A7) == NH_Z);
    set(b, PIN_OE, true);
    after(b, off, PIN_B7, NH_LOW, NH_Z);
    /* The other way. */
    set(b, PIN_DIR, false);
    bench_wire(b, PIN_A0, NH_Z);
    set(b, PIN_B0, true);
    set(b, PIN_OE, false);
    after(b, on, PIN_A0, NH_Z, NH_HIGH);
    CHECK(bench_drives(b, PIN_B0) == NH_Z);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    delays(2, 25, 30, 41);
    delays(4.5, 9, 11, 15);
    delays(6, 7, 9, 12);
    return 0;
}
