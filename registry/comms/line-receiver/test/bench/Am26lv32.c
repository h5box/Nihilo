/* AM26LV32E against SLLS849E, table 8-1 and section 6.6. */
#include "bench.h"

extern const nh_model am26lv32;

static nh_out answers(bench *b, double a, double c) {
    bench_volts(b, PIN_1A, a);
    bench_volts(b, PIN_1B, c);
    bench_run(b, bench_now(b) + 10 * NH_US);
    return bench_drives(b, PIN_1Y);
}

int main(void) {
    bench *b = bench_new(&am26lv32, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, 3.3);
    bench_wire(b, PIN_G, NH_HIGH);
    bench_wire(b, PIN_GN, NH_HIGH);
    /* Open pairs. */
    bench_volts(b, PIN_2A, 0.1);
    bench_volts(b, PIN_3A, 0.1);
    bench_volts(b, PIN_4A, 0.1);
    bench_power(b, true);
    /* 0.2 V are enough anywhere between -7 V and 7 V. */
    CHECK(answers(b, -6.8, -7) == NH_HIGH && answers(b, -7, -6.8) == NH_LOW);
    CHECK(answers(b, 7, 6.8) == NH_HIGH && answers(b, 6.8, 7) == NH_LOW);
    CHECK(answers(b, 1.6, 1.4) == NH_HIGH);
    /* Off only with G low and GN high. */
    bench_wire(b, PIN_G, NH_LOW);
    CHECK(answers(b, 1.6, 1.4) == NH_Z);
    bench_wire(b, PIN_GN, NH_LOW);
    CHECK(answers(b, 1.6, 1.4) == NH_HIGH);
    CHECK(bench_faults(b) == 0 && !bench_log(b)[0]);
    /* Shorted, as by a terminator without a cable. */
    answers(b, 1.4, 1.4);
    CHECK(bench_log(b)[0]);
    bench_free(b);
    return 0;
}
