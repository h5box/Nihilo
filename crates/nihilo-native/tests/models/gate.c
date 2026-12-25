/* Thresholds of the AO3400A, 0.65 V to 1.45 V, and of the AO3401A, 0.5 V to 1.3 V
 * the other way round, from their datasheets. */
#include "bench.h"

#include <math.h>
#include <string.h>

#if HIGH_SIDE
#define LEAST 0.5
#define MOST 1.3
#else
#define LEAST 0.65
#define MOST 1.45
#endif

extern const nh_model gate_model;

/* So much drive that the transistor would conduct with more. */
static void drive(bench *b, double volts) {
    bench_volts(b, PIN_S, HIGH_SIDE ? 5 : 1);
    bench_volts(b, PIN_G, HIGH_SIDE ? 5 - volts : 1 + volts);
}

/* With so many volts between drain and source, and so much current from one to the other. */
static int faults_with(double volts, double across, double amps) {
    bench *b = bench_new(&gate_model, 3);
    drive(b, 0);
    bench_volts(b, PIN_D, HIGH_SIDE ? 5 - across : 1 + across);
    bench_amps(b, ELEMENT_M, amps);
    bench_power(b, true);
    bench_run(b, 95 * NH_MS);
    drive(b, volts);
    bench_run(b, 130 * NH_MS);
    CHECK(bench_faults(b) == 0);
    /* The looks at 110, 120 and 131.1 ms: the gate rests, the threshold is lowered, it is back again. Only then
     * it is known that the source does not follow. */
    bench_run(b, 132 * NH_MS);
    /* What is given from outside, such as the threshold of another piece, counts again. */
    CHECK(bench_leans(b, ELEM_M_VTO) == 0 && isnan(bench_tuned(b, ELEM_M_VTO)));
    int faults = bench_faults(b);
    CHECK(!faults || strstr(bench_log(b), "the gate rests at ") != NULL);
    bench_free(b);
    return faults;
}

static int faults_at(double volts) {
    return faults_with(volts, 1, 0);
}

/* From off to on in 200 ms. */
static void an_edge_is_no_rest(void) {
    bench *b = bench_new(&gate_model, 3);
    drive(b, 0);
    bench_power(b, true);
    for (int ms = 0; ms <= 300; ms++) {
        drive(b, ms < 200 ? ms * 3.3 / 200 : 3.3);
        bench_run(b, (nh_time)ms * NH_MS);
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    CHECK(faults_at(LEAST - 0.01) == 0);
    CHECK(faults_at(LEAST + 0.01) > 0);
    CHECK(faults_at(MOST - 0.01) > 0);
    CHECK(faults_at(MOST + 0.01) == 0);
    CHECK(faults_at(0) == 0 && faults_at(3.3) == 0);
    /* Conducting it holds hardly a voltage, but carries a load; in the line of a signal neither. */
    double between = (LEAST + MOST) / 2;
    CHECK(faults_with(between, 0.01, 1e-3) > 0 && faults_with(between, 0.01, -1e-3) > 0);
    CHECK(faults_with(between, 0.01, 1e-6) == 0);
    an_edge_is_no_rest();
    return 0;
}
