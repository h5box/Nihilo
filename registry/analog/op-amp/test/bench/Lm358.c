/* onsemi LM358/D: 3 V to 32 V (page 1), the inputs work from ground to 2 V below the supply (page 4). */
#include "bench.h"

#include <string.h>

extern const nh_model opamp_model;

static bench *amplifier(void) {
    bench *b = bench_new(&opamp_model, BENCH_PINS);
    bench_param(b, PARAM_FLOOR, 0);
    bench_param(b, PARAM_HEADROOM, 2);
    bench_param(b, PARAM_LEAST, 3);
    bench_param(b, PARAM_MOST, 32);
    return b;
}

int main(void) {
    bench *b = amplifier();
    const int inputs[] = {PIN_INAP, PIN_INAN, PIN_INBP, PIN_INBN};
    for (int i = 0; i < 4; i++)
        bench_volts(b, inputs[i], 1);
    bench_volts(b, PIN_VCC, 5);
    bench_power(b, true);
    bench_run(b, bench_now(b) + 5 * NH_MS);
    CHECK(bench_faults(b) == 0);

    /* One input out of reach is what a comparator does. */
    bench_volts(b, PIN_INAP, 4);
    bench_run(b, bench_now(b) + 5 * NH_MS);
    CHECK(bench_faults(b) == 0);
    bench_volts(b, PIN_INAN, 3.02);
    bench_run(b, bench_now(b) + 1 * NH_MS);
    CHECK(bench_faults(b) > 0);
    CHECK(strstr(bench_log(b), "from 0.00 V to 3.00 V"));
    bench_free(b);

    /* While the supply climbs nothing is judged, and 2.9 V are too few. */
    b = amplifier();
    for (int i = 0; i < 4; i++)
        bench_volts(b, inputs[i], 1.5);
    bench_power(b, true);
    for (int i = 0; i < 40; i++) {
        bench_volts(b, PIN_VCC, 2.9 + 0.1 * i);
        bench_run(b, bench_now(b) + 100 * NH_US);
    }
    bench_run(b, bench_now(b) + 3 * NH_MS);
    CHECK(bench_faults(b) == 0);
    bench_volts(b, PIN_VCC, 2.9);
    bench_run(b, bench_now(b) + 3 * NH_MS);
    CHECK(strstr(bench_log(b), "2.9 V between its supplies"));
    bench_free(b);
    return 0;
}
