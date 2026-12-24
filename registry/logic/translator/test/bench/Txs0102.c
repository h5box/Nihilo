/* TXS0102 against SCES640L, section 7.3, with wires that switch at once. */
#include "bench.h"

#include <string.h>

extern const nh_model pass_gate;

static bench *powered(double a, double b_volts, bool enabled) {
    bench *b = bench_new(&pass_gate, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCCA, a);
    bench_volts(b, PIN_VCCB, b_volts);
    bench_wire(b, PIN_OE, enabled ? NH_HIGH : NH_LOW);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static bool conducts(bench *b) {
    return bench_tuned(b, ELEM_PASS1_CLOSED) == 1;
}

static void a_low_line_closes_the_transistor(void) {
    bench *b = powered(3.3, 5, true);
    CHECK(bench_pulls(b, PIN_A1) == NH_HIGH && bench_pulls(b, PIN_B1) == NH_HIGH);
    bench_wire(b, PIN_A1, NH_HIGH);
    bench_wire(b, PIN_B1, NH_HIGH);
    later(b, NH_US);
    CHECK(!conducts(b));
    bench_wire(b, PIN_B1, NH_LOW);
    later(b, 4300);
    CHECK(!conducts(b));
    later(b, 200);
    CHECK(conducts(b)); /* 4.4 ns */
    /* Released: both sides are pushed up for 30 ns, then the pull-ups hold them. */
    bench_wire(b, PIN_B1, NH_HIGH);
    later(b, 29 * NH_NS);
    CHECK(!conducts(b));
    CHECK(bench_drives(b, PIN_A1) == NH_HIGH && bench_drives(b, PIN_B1) == NH_HIGH);
    later(b, 2 * NH_NS);
    CHECK(bench_drives(b, PIN_A1) == NH_Z && bench_drives(b, PIN_B1) == NH_Z);
    /* The other line has not moved. */
    CHECK(bench_drives(b, PIN_A2) == NH_Z);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

/* A target that stretches the clock holds its side low although the controller has let go. */
static void who_still_holds_the_line_wins(void) {
    bench *b = powered(3.3, 5, true);
    bench_wire(b, PIN_A1, NH_LOW);
    bench_wire(b, PIN_B1, NH_LOW);
    later(b, NH_US);
    CHECK(conducts(b));
    bench_wire(b, PIN_B1, NH_HIGH);
    later(b, NH_US);
    CHECK(conducts(b));
    CHECK(bench_drives(b, PIN_A1) == NH_Z);
    bench_free(b);
}

static void off(void) {
    bench *b = powered(3.3, 5, true);
    bench_wire(b, PIN_A1, NH_LOW);
    later(b, NH_US);
    bench_wire(b, PIN_OE, NH_LOW);
    later(b, 199 * NH_NS);
    CHECK(conducts(b));
    later(b, 2 * NH_NS);
    CHECK(!conducts(b) && bench_pulls(b, PIN_A1) == NH_Z && bench_pulls(b, PIN_B2) == NH_Z);
    bench_wire(b, PIN_OE, NH_HIGH);
    later(b, 201 * NH_NS);
    CHECK(bench_pulls(b, PIN_B2) == NH_HIGH);
    later(b, 40 * NH_NS); /* here B1 rises, because no transistor connects the wires of the bench */
    CHECK(conducts(b));
    bench_volts(b, PIN_VCCB, 0);
    later(b, 10 * NH_MS);
    CHECK(!conducts(b) && bench_pulls(b, PIN_A1) == NH_Z);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void the_higher_supply_belongs_to_b(void) {
    bench *b = powered(3.3, 2.5, true);
    later(b, 20 * NH_MS);
    CHECK(bench_faults(b) > 0 && strstr(bench_log(b), "VCCA has 3.3 V and VCCB only 2.5 V"));
    bench_free(b);
    b = powered(3.3, 3.3, true);
    later(b, 20 * NH_MS);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

int main(void) {
    a_low_line_closes_the_transistor();
    who_still_holds_the_line_wins();
    off();
    the_higher_supply_belongs_to_b();
    return 0;
}
