/* 74HC165 against 74HC_HCT165 rev. 8: table 3, figure 4 and the typical delays of table 7. */
#include "bench.h"

extern const nh_model shift_in;

static const int inputs[] = {PIN_D0, PIN_D1, PIN_D2, PIN_D3, PIN_D4, PIN_D5, PIN_D6, PIN_D7};

static void set(bench *b, int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static void offer(bench *b, unsigned byte) {
    for (int i = 0; i < 8; i++)
        set(b, inputs[i], byte >> i & 1);
}

static bench *powered(double volts) {
    bench *b = bench_new(&shift_in, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, volts);
    set(b, PIN_PL, true);
    set(b, PIN_CP, false);
    set(b, PIN_CE, false);
    set(b, PIN_DS, false);
    offer(b, 0);
    bench_power(b, true);
    return b;
}

static void load(bench *b, unsigned byte) {
    offer(b, byte);
    set(b, PIN_PL, false);
    later(b, 100 * NH_NS);
    set(b, PIN_PL, true);
    later(b, 100 * NH_NS);
    offer(b, ~byte); /* counts no longer */
}

static void clock(bench *b, int pin) {
    set(b, pin, true);
    later(b, 100 * NH_NS);
    set(b, pin, false);
    later(b, 100 * NH_NS);
}

static bool out(bench *b) {
    nh_out q = bench_drives(b, PIN_Q7);
    CHECK(q != NH_Z && bench_drives(b, PIN_Q7_) == (q == NH_HIGH ? NH_LOW : NH_HIGH));
    return q == NH_HIGH;
}

static void reads_the_highest_bit_first(void) {
    bench *b = powered(5);
    /* CP and CE are equal. */
    for (int round = 0; round < 2; round++) {
        load(b, 0xB4);
        set(b, PIN_DS, true);
        unsigned seen = 0;
        for (int i = 0; i < 16; i++) {
            seen = seen << 1 | out(b);
            clock(b, round ? PIN_CE : PIN_CP);
        }
        CHECK(seen == 0xB4FF); /* what came in at DS follows */
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void holds_and_loads(void) {
    bench *b = powered(5);
    load(b, 0x40);
    set(b, PIN_CE, true); /* CP is low: that is a clock */
    later(b, NH_US);
    CHECK(out(b));
    clock(b, PIN_CP);
    CHECK(out(b)); /* held */
    /* While PL is low the output follows D7, and the clock does nothing. */
    set(b, PIN_CE, false);
    set(b, PIN_PL, false);
    offer(b, 0x7F);
    later(b, NH_US);
    CHECK(!out(b));
    clock(b, PIN_CP);
    CHECK(!out(b));
    set(b, PIN_D7, true);
    later(b, NH_US);
    CHECK(out(b));
    bench_free(b);
}

static void after(bench *b, nh_time delay) {
    nh_time start = bench_now(b);
    bool before = out(b);
    bench_run(b, start + delay - 1);
    CHECK(out(b) == before);
    bench_run(b, start + delay);
    CHECK(out(b) != before);
}

static void delays(void) {
    for (int low = 0; low <= 1; low++) {
        bench *b = powered(low ? 2 : 4.5);
        load(b, 0x7F);
        CHECK(!out(b));
        set(b, PIN_CP, true);
        after(b, (low ? 52 : 19) * NH_NS);
        offer(b, 0);
        set(b, PIN_PL, false);
        after(b, (low ? 50 : 18) * NH_NS);
        set(b, PIN_D7, true);
        after(b, (low ? 36 : 13) * NH_NS);
        bench_free(b);
    }
}

static void refuses_a_clock_that_is_too_fast(void) {
    bench *b = powered(2);
    for (int i = 0; i < 4; i++)
        clock(b, PIN_CP); /* 5 MHz */
    CHECK(bench_faults(b) == 0);
    set(b, PIN_CP, true);
    later(b, 90 * NH_NS);
    set(b, PIN_CP, false);
    later(b, 90 * NH_NS);
    set(b, PIN_CP, true);
    CHECK(bench_faults(b) == 1);
    bench_free(b);
}

int main(void) {
    reads_the_highest_bit_first();
    holds_and_loads();
    delays();
    refuses_a_clock_that_is_too_fast();
    return 0;
}
