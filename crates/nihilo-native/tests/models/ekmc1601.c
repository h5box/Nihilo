/* EKMC160111x against pages 2 and 3 of its reference specification. */
#include "bench.h"

extern const nh_model ekmc1601;

static bench *supplied(double metres, double warmer) {
    bench *b = bench_new(&ekmc1601, 3);
    bench_stimulus(b, STIM_WALKS, 0);
    bench_stimulus(b, STIM_METRES, metres);
    bench_stimulus(b, STIM_WARMER, warmer);
    bench_stimulus(b, STIM_SETTLES, 30);
    bench_power(b, true);
    return b;
}
static bool on(const bench *b) {
    return bench_tuned(b, ELEM_SEEN_CLOSED) == 1;
}
/* How often the output comes on within so many seconds */
static int pulses(bench *b, double seconds) {
    nh_time until = bench_now(b) + (nh_time)(seconds * (double)NH_S);
    int n = 0;
    for (bool was = on(b); bench_now(b) < until; was = on(b)) {
        bench_run(b, bench_now(b) + 10 * NH_MS);
        n += on(b) && !was;
    }
    return n;
}

int main(void) {
    /* Table 4-1: up to 7 m at 8 K, up to 5 m at 4 K, here with 1 % for the root between them */
    static const struct {
        double metres, warmer;
        bool seen;
    } ROWS[] = {{6.99, 8, true}, {7.01, 8, false}, {4.94, 4, true}, {5.01, 4, false}, {1, 0, false}};
    for (int i = 0; i < 5; i++) {
        bench *b = supplied(ROWS[i].metres, ROWS[i].warmer);
        /* For its first 30 s it says anything. */
        CHECK(pulses(b, 29) > 5);
        bench_run(b, bench_now(b) + 2 * NH_S);
        CHECK(!on(b) && pulses(b, 10) == 0);
        bench_stimulus(b, STIM_WALKS, 1);
        CHECK(on(b) == ROWS[i].seen);
        CHECK((pulses(b, 10) > 2) == ROWS[i].seen);
        bench_stimulus(b, STIM_WALKS, 0);
        bench_run(b, bench_now(b) + 2 * NH_S);
        CHECK(!on(b));
        CHECK_NEAR(bench_load(b, PIN_VDD), 170e-6, 1e-9);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
    return 0;
}
