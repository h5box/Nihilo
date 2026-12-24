/* The slide switch SK12D07: COM is joined with one side, for a while with both, then with the
 * other, and never with neither but for the bouncing. */
#include "bench.h"

#include <string.h>

extern const nh_model slide_switch;

static bool one(const bench *b) {
    return bench_tuned(b, ELEM_ONE_CLOSED) == 1;
}
static bool three(const bench *b) {
    return bench_tuned(b, ELEM_THREE_CLOSED) == 1;
}

static bench *lying(void) {
    bench *b = bench_new(&slide_switch, 5);
    bench_param(b, PARAM_SHORTING, 1);
    bench_stimulus(b, STIM_POSITION, 0);
    bench_stimulus(b, STIM_TRAVEL, 0.030);
    bench_stimulus(b, STIM_BOUNCE, 0.010);
    bench_power(b, true);
    CHECK(three(b) && !one(b));
    return b;
}

static void joins_all_three_on_its_way(void) {
    bench *b = lying();
    for (int i = 1; i < 60; i++) {
        bool to_one = i % 2;
        nh_time start = bench_now(b);
        bench_stimulus(b, STIM_POSITION, to_one);
        for (int us = 0; us < 45000; us += 10) {
            bench_run(b, start + (nh_time)us * NH_US);
            CHECK(one(b) || three(b));
            CHECK(us < 10010 || us >= 30000 || (one(b) && three(b)));
            CHECK(us < 40010 || (one(b) == to_one && three(b) == !to_one));
        }
    }
    CHECK(bench_log(b)[0] == 0);
    bench_free(b);
}

static void says_when_that_is_a_short_circuit(void) {
    /* volts on ONE, COM and THREE while both contacts are closed, and what is found */
    static const struct {
        double one, com, three;
        const char *said;
    } cases[] = {{3.1, 1.6, 0.1, "50.0 A flow from ONE to THREE"},
                 {0, 0.06, 0.12, "2.0 A flow from THREE to ONE"},
                 {1.65, 1.65, 1.65, NULL},
                 {1.6501, 1.65, 1.6499, NULL}, /* 3 mA through two resistors */
                 {3.3, 3.27, 3.3, NULL}};      /* both feed COM */
    for (int i = 0; i < 5; i++) {
        bench *b = lying();
        bench_volts(b, PIN_ONE, cases[i].one);
        bench_volts(b, PIN_COM, cases[i].com);
        bench_volts(b, PIN_THREE, cases[i].three);
        for (int k = 0; k < 4; k++) {
            bench_stimulus(b, STIM_POSITION, k % 2 == 0);
            bench_run(b, bench_now(b) + 60 * NH_MS);
        }
        CHECK(bench_faults(b) == (cases[i].said != NULL));
        CHECK(cases[i].said == NULL || strstr(bench_log(b), cases[i].said) != NULL);
        bench_free(b);
    }
}

int main(void) {
    joins_all_three_on_its_way();
    says_when_that_is_a_short_circuit();
    return 0;
}
