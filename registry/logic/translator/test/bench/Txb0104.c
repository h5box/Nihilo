/* TXB0104 against SCES650K, section 7.3. */
#include "bench.h"

extern const nh_model weak_buffer;

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static bool weak(bench *b, int pin, nh_out level) {
    return bench_drives(b, pin) == NH_Z && bench_pulls(b, pin) == level;
}

int main(void) {
    bench *b = bench_new(&weak_buffer, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCCA, 1.8);
    bench_volts(b, PIN_VCCB, 5);
    bench_wire(b, PIN_OE, NH_LOW);
    bench_power(b, true);
    later(b, NH_US);
    CHECK(weak(b, PIN_A1, NH_Z) && weak(b, PIN_B1, NH_Z));
    bench_wire(b, PIN_OE, NH_HIGH);
    later(b, 999 * NH_NS);
    CHECK(weak(b, PIN_B1, NH_Z));
    later(b, 2 * NH_NS);
    CHECK(weak(b, PIN_A1, NH_LOW) && weak(b, PIN_B1, NH_LOW));

    /* A rises: B is pushed for 10 ns after 4.9 ns, then held weakly. */
    bench_wire(b, PIN_A1, NH_HIGH);
    later(b, 4800);
    CHECK(bench_drives(b, PIN_B1) == NH_Z);
    later(b, 200);
    CHECK(bench_drives(b, PIN_B1) == NH_HIGH);
    later(b, 11 * NH_NS);
    CHECK(weak(b, PIN_A1, NH_HIGH) && weak(b, PIN_B1, NH_HIGH));
    /* Nobody drives any more: the level stays. */
    bench_wire(b, PIN_A1, NH_Z);
    later(b, NH_US);
    CHECK(weak(b, PIN_B1, NH_HIGH) && bench_level(b, PIN_A1));
    /* Now B is the stronger one. */
    bench_wire(b, PIN_B1, NH_LOW);
    later(b, NH_US);
    CHECK(weak(b, PIN_A1, NH_LOW));
    /* Another line has nothing to do with it. */
    CHECK(weak(b, PIN_A3, NH_LOW) && weak(b, PIN_B4, NH_LOW));

    bench_wire(b, PIN_OE, NH_LOW);
    later(b, 17 * NH_NS);
    CHECK(weak(b, PIN_A1, NH_Z) && weak(b, PIN_B1, NH_Z));
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return 0;
}
