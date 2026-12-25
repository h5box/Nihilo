/* TI SBOS562G: each input works from the lower supply to 1 V below the upper one (page 6), 3 V to 36 V (page 5). */
#include "bench.h"

extern const nh_model opamp_model;

static bool good(double supply, double lower, double plus, double minus) {
    bench *b = bench_new(&opamp_model, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, supply);
    bench_volts(b, PIN_VEE, lower);
    bench_volts(b, PIN_INP, plus);
    bench_volts(b, PIN_INN, minus);
    bench_power(b, true);
    bench_run(b, 5 * NH_MS);
    int faults = bench_faults(b);
    bench_free(b);
    return faults == 0;
}

int main(void) {
    CHECK(good(5, 0, 0, 0));
    CHECK(good(5, 0, 3.95, 3.95));
    CHECK(!good(5, 0, 4.05, 2));
    CHECK(!good(5, 0, 2, -0.05));
    CHECK(good(15, -15, -14.9, 13.9));
    CHECK(good(36, 0, 10, 10));
    CHECK(!good(2.9, 0, 1, 1));
    CHECK(!good(18.5, -18, 0, 0));
    return 0;
}
