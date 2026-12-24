/* The slide switch MSK12C02: COM is joined with one side or the other, never with both. */
#include "bench.h"

extern const nh_model slide_switch;

static bool one(const bench *b) {
    return bench_tuned(b, ELEM_ONE_CLOSED) == 1;
}
static bool three(const bench *b) {
    return bench_tuned(b, ELEM_THREE_CLOSED) == 1;
}

int main(void) {
    bench *b = bench_new(&slide_switch, 7);
    bench_param(b, PARAM_SHORTING, 0);
    bench_stimulus(b, STIM_POSITION, 0);
    bench_stimulus(b, STIM_TRAVEL, 0.005);
    bench_stimulus(b, STIM_BOUNCE, 0.010);
    bench_power(b, true);
    CHECK(three(b) && !one(b));
    int bounced = 0;
    for (int i = 1; i < 60; i++) {
        bool to_one = i % 2;
        nh_time start = bench_now(b);
        bench_stimulus(b, STIM_POSITION, to_one);
        bool was = false;
        for (int us = 0; us < 20000; us += 10) {
            bench_run(b, start + (nh_time)us * NH_US);
            CHECK(!(one(b) && three(b)));
            CHECK(us >= 5000 || (!one(b) && !three(b)));
            CHECK(us < 15010 || (one(b) == to_one && three(b) == !to_one));
            CHECK(!(to_one ? three(b) : one(b)));
            bounced += was && !one(b) && !three(b);
            was = one(b) || three(b);
        }
    }
    CHECK(bounced > 59);
    /* Pushed back before it has arrived. */
    bench_stimulus(b, STIM_POSITION, 0);
    bench_run(b, bench_now(b) + 2 * NH_MS);
    bench_stimulus(b, STIM_POSITION, 1);
    bench_run(b, bench_now(b) + 20 * NH_MS);
    CHECK(one(b) && !three(b));
    bench_free(b);
    return 0;
}
