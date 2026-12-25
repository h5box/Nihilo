/* ST Doc ID 2298: 6 V to 36 V in all (page 3), the inputs work up to 4 V from either supply (page 4). */
#include "bench.h"

extern const nh_model opamp_model;

static bench *amplifier(void) {
    bench *b = bench_new(&opamp_model, BENCH_PINS);
    bench_param(b, PARAM_FLOOR, 4);
    bench_param(b, PARAM_HEADROOM, 4);
    bench_param(b, PARAM_LEAST, 6);
    bench_param(b, PARAM_MOST, 36);
    return b;
}

static bench *between(double low, double high, double in) {
    bench *b = amplifier();
    bench_volts(b, PIN_VCC, high);
    bench_volts(b, PIN_VEE, low);
    const int inputs[] = {PIN_INAP, PIN_INAN, PIN_INBP, PIN_INBN};
    for (int i = 0; i < 4; i++)
        bench_volts(b, inputs[i], in);
    bench_power(b, true);
    bench_run(b, 5 * NH_MS);
    return b;
}

int main(void) {
    static const struct {
        double low, high, in;
        bool good;
    } cases[] = {
        {-15, 15, 0, true},      {-15, 15, 10.9, true}, {-15, 15, 11.1, false}, {-15, 15, -10.9, true},
        {-15, 15, -11.1, false}, {0, 12, 6, true},      {0, 12, 1, false},      {-2.5, 2.5, 0, false},
    };
    for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        bench *b = between(cases[i].low, cases[i].high, cases[i].in);
        CHECK((bench_faults(b) == 0) == cases[i].good);
        bench_free(b);
    }
    return 0;
}
