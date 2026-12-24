/* CH334F against its data sheet V2.91, pages 10, 11, 19 and 20. */
#include "bench.h"

extern const nh_model ch334;

static bool attached(const bench *b) {
    return bench_tuned(b, ELEM_PULL_CLOSED) == 1;
}
static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

int main(void) {
    bench *b = bench_new(&ch334, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_V5, 5);
    bench_volts(b, PIN_VDD33, 3.3);
    bench_power(b, true);
    later(b, 4900 * NH_US);
    CHECK(!attached(b));
    later(b, 2200 * NH_US);
    CHECK(attached(b) && bench_drives(b, PIN_PWREN) == NH_HIGH);
    CHECK_NEAR(bench_load(b, PIN_VDD33), 0.12e-3, 1e-9);
    bench_stimulus(b, STIM_COMPUTER, 1);
    later(b, 2 * NH_MS);
    CHECK(bench_drives(b, PIN_PWREN) == NH_LOW);
    CHECK_NEAR(bench_load(b, PIN_VDD33), 0.3e-3, 1e-9);
    bench_stimulus(b, STIM_DEVICES, 1);
    later(b, 2 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VDD33), 42e-3, 1e-9);
    bench_stimulus(b, STIM_DEVICES, 4);
    later(b, 2 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VDD33), 85e-3, 1e-9);
    /* Too much: off, and it stays off until the computer begins again. */
    bench_wire(b, PIN_OVCUR, NH_LOW);
    CHECK(bench_drives(b, PIN_PWREN) == NH_HIGH);
    bench_wire(b, PIN_OVCUR, NH_Z);
    later(b, 20 * NH_MS);
    CHECK(bench_drives(b, PIN_PWREN) == NH_HIGH);
    bench_stimulus(b, STIM_COMPUTER, 0);
    later(b, 2 * NH_MS);
    bench_stimulus(b, STIM_COMPUTER, 1);
    later(b, 2 * NH_MS);
    CHECK(bench_drives(b, PIN_PWREN) == NH_LOW);
    /* A reset has to be longer than 4 us. */
    bench_wire(b, PIN_RESET, NH_LOW);
    later(b, 3 * NH_US);
    bench_wire(b, PIN_RESET, NH_Z);
    later(b, 10 * NH_US);
    CHECK(attached(b));
    bench_wire(b, PIN_RESET, NH_LOW);
    later(b, 10 * NH_US);
    CHECK(!attached(b) && bench_drives(b, PIN_PWREN) == NH_HIGH);
    bench_wire(b, PIN_RESET, NH_Z);
    later(b, 7 * NH_MS);
    CHECK(attached(b) && bench_faults(b) == 0);
    /* Between the two ranges of V5. */
    bench_volts(b, PIN_V5, 4);
    later(b, 2 * NH_MS);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
    return 0;
}
