/* TI SBOS445: each input works from 0.1 V above the lower to 0.1 V below the upper supply (page 3). */
#include "bench.h"

extern const nh_model opamp_model;

static bool good(double plus, double minus) {
    bench *b = bench_new(&opamp_model, BENCH_PINS);
    bench_param(b, PARAM_FLOOR, 0.1);
    bench_param(b, PARAM_HEADROOM, 0.1);
    bench_param(b, PARAM_LEAST, 1.8);
    bench_param(b, PARAM_MOST, 5.5);
    bench_volts(b, PIN_VCC, 3.3);
    bench_volts(b, PIN_INP, plus);
    bench_volts(b, PIN_INN, minus);
    bench_power(b, true);
    bench_run(b, 5 * NH_MS);
    int faults = bench_faults(b);
    bench_free(b);
    return faults == 0;
}

int main(void) {
    CHECK(good(1.6, 1.6));
    CHECK(good(0.1, 3.2));
    CHECK(!good(0.05, 1.6));
    CHECK(!good(1.6, 3.25));
    return 0;
}
