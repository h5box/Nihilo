/* AM26LV32E against SLLS849E, table 8-1. What it makes of its lines is in the circuit, see main.nhl. */
#include "bench.h"

extern const nh_model am26lv32;

static bool on(bench *b) {
    bench_run(b, bench_now(b) + 1 * NH_US);
    return bench_tuned(b, ELEM_ENABLE1_CLOSED) > 0 && bench_tuned(b, ELEM_ENABLE4_CLOSED) > 0;
}

int main(void) {
    bench *b = bench_new(&am26lv32, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_wire(b, PIN_G, NH_HIGH);
    bench_wire(b, PIN_GN, NH_HIGH);
    /* Open pairs, and one far below ground. */
    bench_volts(b, PIN_1A, -6.8);
    bench_volts(b, PIN_1B, -7);
    bench_volts(b, PIN_2A, 0.1);
    bench_volts(b, PIN_3A, 0.1);
    bench_volts(b, PIN_4A, 0.1);
    bench_power(b, true);
    CHECK(on(b));
    /* Off only with G low and GN high. */
    bench_wire(b, PIN_G, NH_LOW);
    CHECK(!on(b));
    bench_wire(b, PIN_GN, NH_LOW);
    CHECK(on(b));
    bench_run(b, 1 * NH_MS);
    CHECK(bench_faults(b) == 0 && !bench_log(b)[0]);
    /* Shorted, as by a terminator without a cable. */
    bench_volts(b, PIN_1A, -7);
    bench_run(b, 2 * NH_MS);
    CHECK(bench_log(b)[0]);
    bench_free(b);
    return 0;
}
