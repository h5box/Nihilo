/* 74HC595 against 74HC_HCT595 rev. 12: table 3, figure 5 and the typical delays of table 7. */
#include "bench.h"

#include <string.h>

extern const nh_model shift_out;

static const int outputs[] = {PIN_Q0, PIN_Q1, PIN_Q2, PIN_Q3, PIN_Q4, PIN_Q5, PIN_Q6, PIN_Q7};

static void set(bench *b, int pin, bool high) {
    bench_wire(b, pin, high ? NH_HIGH : NH_LOW);
}

static bench *powered(double volts) {
    bench *b = bench_new(&shift_out, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VCC, volts);
    set(b, PIN_MR, true);
    set(b, PIN_OE, false);
    set(b, PIN_SHCP, false);
    set(b, PIN_STCP, false);
    set(b, PIN_DS, false);
    bench_power(b, true);
    return b;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

static void pulse(bench *b, int pin) {
    set(b, pin, true);
    later(b, 105 * NH_NS);
    set(b, pin, false);
    later(b, 105 * NH_NS);
}

static void put(bench *b, unsigned byte) {
    for (int i = 7; i >= 0; i--) {
        set(b, PIN_DS, byte >> i & 1);
        pulse(b, PIN_SHCP);
    }
}

/* What the outputs show, or -1 if all are off. */
static int shown(bench *b) {
    int value = 0, off = 0;
    for (int i = 0; i < 8; i++) {
        value |= (bench_drives(b, outputs[i]) == NH_HIGH) << i;
        off += bench_drives(b, outputs[i]) == NH_Z;
    }
    CHECK(off == 0 || off == 8);
    return off ? -1 : value;
}

static void shifts_stores_and_lets_go(void) {
    bench *b = powered(5);
    CHECK(shown(b) != 0); /* nobody may rely on zeros */
    put(b, 0x2D);
    pulse(b, PIN_STCP);
    CHECK(shown(b) == 0x2D);
    put(b, 0x81);
    CHECK(shown(b) == 0x2D); /* not yet stored */
    /* The byte before comes out at Q7S, its highest bit first. */
    pulse(b, PIN_STCP);
    for (int i = 7; i >= 0; i--) {
        CHECK(bench_drives(b, PIN_Q7S) == (0x81 >> i & 1 ? NH_HIGH : NH_LOW));
        pulse(b, PIN_SHCP);
    }
    set(b, PIN_OE, true);
    later(b, NH_US);
    CHECK(shown(b) == -1 && bench_drives(b, PIN_Q7S) != NH_Z);
    set(b, PIN_OE, false);
    later(b, NH_US);
    CHECK(shown(b) == 0x81);
    CHECK(bench_faults(b) == 0);
    bench_free(b);
}

static void master_reset_spares_the_outputs(void) {
    bench *b = powered(5);
    put(b, 0xFF);
    pulse(b, PIN_STCP);
    set(b, PIN_MR, false);
    later(b, 105 * NH_NS);
    CHECK(shown(b) == 0xFF && bench_drives(b, PIN_Q7S) == NH_LOW);
    set(b, PIN_DS, true);
    pulse(b, PIN_SHCP); /* does nothing */
    set(b, PIN_MR, true);
    pulse(b, PIN_STCP);
    CHECK(shown(b) == 0);
    bench_free(b);
}

/* With both clocks tied together the outputs are one step behind. */
static void both_clocks_together(void) {
    bench *b = powered(5);
    put(b, 0);
    for (int i = 0; i < 3; i++) {
        set(b, PIN_DS, true);
        set(b, PIN_SHCP, true);
        set(b, PIN_STCP, true);
        later(b, 105 * NH_NS);
        CHECK(shown(b) == (1 << i) - 1);
        set(b, PIN_SHCP, false);
        set(b, PIN_STCP, false);
        later(b, 105 * NH_NS);
    }
    bench_free(b);
}

static void after(bench *b, nh_time start, nh_time delay, int pin, nh_out before, nh_out then) {
    bench_run(b, start + delay - 1);
    CHECK(bench_drives(b, pin) == before);
    bench_run(b, start + delay);
    CHECK(bench_drives(b, pin) == then);
}

static void delays(void) {
    for (int low = 0; low <= 1; low++) {
        bench *b = powered(low ? 2 : 4.5);
        put(b, 0x7F);
        later(b, NH_US);
        set(b, PIN_SHCP, true);
        after(b, bench_now(b), (low ? 52 : 19) * NH_NS, PIN_Q7S, NH_LOW, NH_HIGH);
        set(b, PIN_STCP, true);
        bench_run(b, bench_now(b) + NH_US);
        set(b, PIN_STCP, false);
        set(b, PIN_MR, false);
        after(b, bench_now(b), (low ? 47 : 17) * NH_NS, PIN_Q7S, NH_HIGH, NH_LOW);
        set(b, PIN_STCP, true);
        after(b, bench_now(b), (low ? 55 : 20) * NH_NS, PIN_Q7, NH_HIGH, NH_LOW);
        set(b, PIN_OE, true);
        after(b, bench_now(b), (low ? 41 : 15) * NH_NS, PIN_Q3, NH_LOW, NH_Z);
        set(b, PIN_OE, false);
        after(b, bench_now(b), (low ? 47 : 17) * NH_NS, PIN_Q3, NH_Z, NH_LOW);
        CHECK(bench_faults(b) == 0);
        bench_free(b);
    }
}

/* 24 MHz at 4.5 V, 4.8 MHz at 2 V: 14.8 MHz at 3.3 V. */
static void refuses_a_clock_that_is_too_fast(void) {
    for (int fast = 0; fast <= 1; fast++) {
        bench *b = powered(3.3);
        for (int i = 0; i < 8; i++) {
            set(b, PIN_SHCP, true);
            later(b, (fast ? 32 : 35) * NH_NS);
            set(b, PIN_SHCP, false);
            later(b, (fast ? 32 : 35) * NH_NS);
        }
        CHECK(bench_faults(b) == fast);
        CHECK(!fast || strstr(bench_log(b), "SHCP runs at 15.6 MHz: at 3.3 V the limit is 14.8 MHz"));
        bench_free(b);
    }
}

int main(void) {
    shifts_stores_and_lets_go();
    master_reset_spares_the_outputs();
    both_clocks_together();
    delays();
    refuses_a_clock_that_is_too_fast();
    return 0;
}
