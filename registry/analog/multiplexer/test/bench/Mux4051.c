/* CD4051B against SCHS047H: the table of section 8.4 and the times of section 6.5. */
#include "bench.h"

extern const nh_model multiplexer_model;

static const int CLOSED[8] = {ELEM_X0_CLOSED, ELEM_X1_CLOSED, ELEM_X2_CLOSED, ELEM_X3_CLOSED,
                              ELEM_X4_CLOSED, ELEM_X5_CLOSED, ELEM_X6_CLOSED, ELEM_X7_CLOSED};

static bench *powered(double volts, double below) {
    bench *b = bench_new(&multiplexer_model, BENCH_PINS);
    BENCH_DEFAULTS(b);
    bench_volts(b, PIN_VDD, volts);
    bench_volts(b, PIN_VEE, below);
    bench_wire(b, PIN_A, NH_LOW);
    bench_wire(b, PIN_B, NH_LOW);
    bench_wire(b, PIN_C, NH_LOW);
    bench_wire(b, PIN_INH, NH_LOW);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static void later(bench *b, nh_time t) {
    bench_run(b, bench_now(b) + t);
}

/* The switch that is closed, -1 for none, -2 for several. */
static int closed(bench *b) {
    int found = -1;
    for (int i = 0; i < 8; i++)
        if (bench_tuned(b, CLOSED[i]) == 1)
            found = found == -1 ? i : -2;
    return found;
}

static void the_address_chooses(void) {
    bench *b = powered(5, 0);
    for (int i = 0; i < 8; i++) {
        bench_wire(b, PIN_A, i & 1 ? NH_HIGH : NH_LOW);
        bench_wire(b, PIN_B, i & 2 ? NH_HIGH : NH_LOW);
        bench_wire(b, PIN_C, i & 4 ? NH_HIGH : NH_LOW);
        later(b, NH_US);
        CHECK(closed(b) == i);
    }
    bench_wire(b, PIN_INH, NH_HIGH);
    later(b, NH_US);
    CHECK(closed(b) == -1);
    bench_free(b);
}

static void one_opens_before_the_next_closes(void) {
    bench *b = powered(5, 0);
    bench_wire(b, PIN_A, NH_HIGH);
    later(b, 449 * NH_NS);
    CHECK(closed(b) == 0);
    later(b, 2 * NH_NS);
    CHECK(closed(b) == -1); /* 450 ns */
    later(b, 268 * NH_NS);
    CHECK(closed(b) == -1);
    later(b, 2 * NH_NS);
    CHECK(closed(b) == 1); /* 720 ns */
    /* A glitch that is over before the switch opens changes nothing. */
    bench_wire(b, PIN_A, NH_LOW);
    later(b, 200 * NH_NS);
    bench_wire(b, PIN_A, NH_HIGH);
    later(b, 2 * NH_US);
    CHECK(closed(b) == 1);
    bench_free(b);
}

static void more_supply_makes_it_better(void) {
    bench *b = powered(5, 0);
    CHECK_NEAR(bench_tuned(b, ELEM_X3_RON), 470, 0.01);
    /* What counts is the voltage between VDD and VEE. */
    bench_volts(b, PIN_VEE, -5);
    later(b, 20 * NH_MS);
    CHECK_NEAR(bench_tuned(b, ELEM_X3_RON), 180, 0.01);
    CHECK(bench_faults(b) == 0);
    /* A signal may go as far as the supplies, below ground as well. */
    bench_volts(b, PIN_CH6, -5);
    later(b, 20 * NH_MS);
    CHECK(bench_faults(b) == 0);
    bench_volts(b, PIN_CH6, -6);
    later(b, 20 * NH_MS);
    CHECK(bench_faults(b) == 1);
    bench_volts(b, PIN_CH6, 0);
    later(b, 20 * NH_MS);
    bench_volts(b, PIN_VEE, 1);
    later(b, 20 * NH_MS);
    CHECK(bench_faults(b) == 3); /* and CH6 is below VEE now */
    bench_free(b);
}

int main(void) {
    the_address_chooses();
    one_opens_before_the_next_closes();
    more_supply_makes_it_better();
    return 0;
}
