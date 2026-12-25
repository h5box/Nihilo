/* LM393 against LM393/D: the response time of page 3, 1.3 us with 5 mV more than enough, 300 ns with logic levels. */
#include "bench.h"

extern const nh_model comparator_model;

static bench *b;

static void later(nh_time t) {
    bench_run(b, bench_now(b) + t);
}
static bool high(void) {
    return bench_drives(b, PIN_OUTA) == NH_Z;
}
/* So many volts between the inputs for so long, and then -0.5 V; how long the output has been high until 10 us later.
 */
static nh_time answers(double above, nh_time lasts) {
    const nh_time step = 20 * NH_NS;
    nh_time sum = 0, begin = bench_now(b);
    bench_volts(b, PIN_INAP, 1 + above);
    while (bench_now(b) < begin + lasts + 10 * NH_US) {
        if (bench_now(b) >= begin + lasts)
            bench_volts(b, PIN_INAP, 0.5);
        later(step);
        sum += high() ? step : 0;
    }
    return sum;
}

int main(void) {
    b = bench_new(&comparator_model, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 12);
    bench_volts(b, PIN_INAN, 1);
    bench_volts(b, PIN_INAP, 0.5);
    bench_volts(b, PIN_INBN, 1);
    bench_power(b, true);
    later(20 * NH_US);
    CHECK(!high());
    /* Gone before the response time is over: nothing comes, whenever within the model's looks it falls. */
    for (int i = 0; i < 60; i++) {
        CHECK(answers(0.005, 500 * NH_NS + (nh_time)i * 10 * NH_NS) == 0);
        later(130 * NH_NS);
    }
    /* What lasts longer is seen, and ends. */
    nh_time t = answers(0.005, 20 * NH_US);
    CHECK(t > 10 * NH_US && t < 21 * NH_US);
    CHECK(!high());
    bench_free(b);
    return 0;
}
