/* The model `gate` with several gates that are switched on and off: SN74LVC2G241. */
#include "bench.h"

extern const nh_model gate;

static void set(bench *b, int pin, bool high) {
    bench_volts(b, pin, high ? 3.3 : 0);
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
}

/* The function table: 1OE enables when low, 2OE when high. */
int main(void) {
    bench *b = bench_new(&gate, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    set(b, PIN_1OE, true);
    set(b, PIN_2OE, false);
    bench_power(b, true);
    CHECK(bench_drives(b, PIN_1Y) == NH_Z && bench_drives(b, PIN_2Y) == NH_Z);
    for (int row = 0; row < 16; row++) {
        bool oe1 = row & 1, a1 = row & 2, oe2 = row & 4, a2 = row & 8;
        set(b, PIN_1OE, oe1);
        set(b, PIN_1A, a1);
        set(b, PIN_2OE, oe2);
        set(b, PIN_2A, a2);
        bench_run(b, bench_now(b) + NH_US);
        CHECK(bench_drives(b, PIN_1Y) == (oe1 ? NH_Z : a1 ? NH_HIGH : NH_LOW));
        CHECK(bench_drives(b, PIN_2Y) == (!oe2 ? NH_Z : a2 ? NH_HIGH : NH_LOW));
    }
    /* Both enable lines together turn a one-wire bus round without a gap or an overlap. */
    set(b, PIN_1A, true);
    set(b, PIN_2A, true);
    set(b, PIN_1OE, false);
    set(b, PIN_2OE, false);
    bench_run(b, bench_now(b) + NH_US);
    CHECK(bench_drives(b, PIN_1Y) == NH_HIGH && bench_drives(b, PIN_2Y) == NH_Z);
    nh_time start = bench_now(b);
    set(b, PIN_1OE, true);
    set(b, PIN_2OE, true);
    bench_run(b, start + 4299);
    CHECK(bench_drives(b, PIN_1Y) == NH_HIGH && bench_drives(b, PIN_2Y) == NH_Z);
    bench_run(b, start + 4300);
    CHECK(bench_drives(b, PIN_1Y) == NH_Z && bench_drives(b, PIN_2Y) == NH_HIGH);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return 0;
}
