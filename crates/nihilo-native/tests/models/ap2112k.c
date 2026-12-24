/* The discharge of the output against the AP2112 datasheet: 60 ohm with EN low. */
#include "bench.h"

#include <stddef.h>

extern const nh_model ap2112k;

static void discharges_only_while_switched_off_and_supplied(void) {
    bench *b = bench_new(&ap2112k, 5);
    bench_volts(b, PIN_VIN, 0);
    bench_power(b, true);
    bench_run(b, NH_S);
    CHECK(bench_tuned(b, ELEM_DISCHARGE_CLOSED) != 1);
    /* The supply comes first, then EN, which goes away again. */
    bench_volts(b, PIN_VIN, 5);
    bench_run(b, bench_now(b) + 10 * NH_MS);
    CHECK(bench_tuned(b, ELEM_DISCHARGE_CLOSED) == 1);
    bench_wire(b, PIN_EN, NH_HIGH);
    CHECK(bench_tuned(b, ELEM_DISCHARGE_CLOSED) == 0);
    bench_wire(b, PIN_EN, NH_LOW);
    CHECK(bench_tuned(b, ELEM_DISCHARGE_CLOSED) == 1);
    bench_volts(b, PIN_VIN, 0);
    bench_run(b, bench_now(b) + 10 * NH_MS);
    CHECK(bench_tuned(b, ELEM_DISCHARGE_CLOSED) == 0);
    bench_free(b);
}

/* EN tied to the input: both go together. */
static void leaves_the_output_alone_when_the_supply_goes(void) {
    bench *b = bench_new(&ap2112k, 5);
    bench_volts(b, PIN_VIN, 5);
    bench_wire(b, PIN_EN, NH_HIGH);
    bench_power(b, true);
    bench_volts(b, PIN_VIN, 0.4);
    bench_wire(b, PIN_EN, NH_LOW);
    bench_run(b, NH_S);
    CHECK(bench_tuned(b, ELEM_DISCHARGE_CLOSED) != 1);
    bench_free(b);
}

int main(void) {
    discharges_only_while_switched_off_and_supplied();
    leaves_the_output_alone_when_the_supply_goes();
    return 0;
}
