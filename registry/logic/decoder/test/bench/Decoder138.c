/* 74HC138 against 74HC_HCT138 rev. 10: table 3 and the typical delays of table 7. */
#include "bench.h"

extern const nh_model decode;

static const int inputs[] = {PIN_A0, PIN_A1, PIN_A2, PIN_E1, PIN_E2, PIN_E3};
static const int outputs[] = {PIN_Y0, PIN_Y1, PIN_Y2, PIN_Y3, PIN_Y4, PIN_Y5, PIN_Y6, PIN_Y7};

static void set(bench *b, int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
}

static bench *powered(double volts) {
    bench *b = bench_new(&decode, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, volts);
    for (int i = 0; i < 6; i++)
        set(b, inputs[i], false);
    bench_power(b, true);
    return b;
}

static void function_table(void) {
    bench *b = powered(5);
    for (int row = 0; row < 64; row++) {
        for (int i = 0; i < 6; i++)
            set(b, inputs[i], row >> i & 1);
        bench_run(b, bench_now(b) + NH_US);
        for (int i = 0; i < 8; i++)
            CHECK(bench_drives(b, outputs[i]) == (row >> 3 == 4 && i == (row & 7) ? NH_LOW : NH_HIGH));
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void delays(void) {
    for (int low = 0; low <= 1; low++) {
        bench *b = powered(low ? 2 : 4.5);
        nh_time enable = (low ? 47 : 17) * NH_NS, address = (low ? 41 : 15) * NH_NS;
        set(b, PIN_E3, true);
        nh_time start = bench_now(b);
        bench_run(b, start + enable - 1);
        CHECK(bench_drives(b, PIN_Y0) == NH_HIGH);
        bench_run(b, start + enable);
        CHECK(bench_drives(b, PIN_Y0) == NH_LOW);
        start = bench_now(b);
        set(b, PIN_A2, true);
        bench_run(b, start + address - 1);
        CHECK(bench_drives(b, PIN_Y0) == NH_LOW && bench_drives(b, PIN_Y4) == NH_HIGH);
        bench_run(b, start + address);
        CHECK(bench_drives(b, PIN_Y0) == NH_HIGH && bench_drives(b, PIN_Y4) == NH_LOW);
        bench_free(b);
    }
}

int main(void) {
    function_table();
    delays();
    return 0;
}
