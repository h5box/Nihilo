/* The level shifter SN74LV1T34. */
#include "bench.h"

extern const nh_model buffer;

static bench *powered(void) {
    bench *b = bench_new(&buffer, 5);
    bench_volts(b, PIN_VCC, 5);
    bench_wire(b, PIN_A, NH_LOW);
    bench_volts(b, PIN_A, 0);
    bench_power(b, true);
    bench_run(b, NH_US);
    return b;
}

static void input(bench *b, nh_out level, double volts) {
    bench_volts(b, PIN_A, volts);
    bench_wire(b, PIN_A, level);
}

/* 2.7 ns is the typical delay at 5 V and 15 pF. */
static void follows_after_its_delay(void) {
    bench *b = powered();
    CHECK(bench_drives(b, PIN_Y) == NH_LOW);
    for (int i = 1; i <= 4; i++) {
        nh_out now = i % 2 ? NH_HIGH : NH_LOW, before = i % 2 ? NH_LOW : NH_HIGH;
        nh_time start = (nh_time)i * 10 * NH_US;
        bench_run(b, start);
        input(b, now, i % 2 ? 3.3 : 0);
        bench_run(b, start + 2699);
        CHECK(bench_drives(b, PIN_Y) == before);
        bench_run(b, start + 2700);
        CHECK(bench_drives(b, PIN_Y) == now);
    }
    bench_free(b);
}

static void changes(const bench *b, int *rises, int *falls) {
    const bench_edge *e;
    *rises = *falls = 0;
    for (int i = 0, n = bench_edges(b, &e); i < n; i++)
        if (e[i].pin == PIN_Y)
            *(e[i].high ? rises : falls) += 1;
}

static void swallows_what_is_shorter_than_its_delay(void) {
    bench *b = powered();
    int rises, falls;
    input(b, NH_HIGH, 3.3);
    bench_run(b, bench_now(b) + 2600);
    input(b, NH_LOW, 0);
    bench_run(b, bench_now(b) + NH_US);
    changes(b, &rises, &falls);
    CHECK(rises == 0 && falls == 0);
    input(b, NH_HIGH, 3.3);
    bench_run(b, bench_now(b) + 2800);
    input(b, NH_LOW, 0);
    bench_run(b, bench_now(b) + NH_US);
    changes(b, &rises, &falls);
    CHECK(rises == 1 && falls == 1);
    bench_free(b);
}

/* A pattern as fast as addressable lights need it arrives in full. */
static void passes_800_kilohertz(void) {
    bench *b = powered();
    int rises, falls;
    for (int i = 0; i < 1000; i++) {
        input(b, NH_HIGH, 3.3);
        bench_run(b, bench_now(b) + 350 * NH_NS);
        input(b, NH_LOW, 0);
        bench_run(b, bench_now(b) + 900 * NH_NS);
    }
    changes(b, &rises, &falls);
    CHECK(rises == 1000 && falls == 1000);
    bench_free(b);
}

static void draws_more_when_the_input_is_only_half_high(void) {
    bench *b = powered();
    CHECK_NEAR(bench_load(b, PIN_VCC), 1e-6, 1e-9); /* limit at 25 C */
    bench_volts(b, PIN_VCC, 5.5);
    input(b, NH_HIGH, 3.4);
    bench_run(b, bench_now(b) + 2 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1.35e-3 + 1e-6, 1e-9); /* test condition of the datasheet */
    bench_volts(b, PIN_VCC, 5);
    input(b, NH_LOW, 0);
    bench_run(b, bench_now(b) + 2 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1e-6, 1e-9);
    input(b, NH_HIGH, 5);
    bench_run(b, bench_now(b) + 2 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1e-6, 1e-9);
    bench_volts(b, PIN_VCC, 3.3); /* 5 V at the input are allowed then, too */
    input(b, NH_LOW, 0);
    input(b, NH_HIGH, 5);
    bench_run(b, bench_now(b) + 2 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1e-6, 1e-9);
    bench_free(b);
}

/* A slow edge has only just crossed the threshold when it is noticed. */
static void looks_at_the_input_when_it_has_settled(void) {
    bench *b = powered();
    input(b, NH_HIGH, 1.5);
    bench_run(b, bench_now(b) + 100 * NH_NS);
    bench_volts(b, PIN_A, 5);
    bench_run(b, bench_now(b) + 2 * NH_US);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1e-6, 1e-9);
    bench_free(b);
}

/* The part comes on long before its supply is complete, and that may sag later. */
static void follows_the_supply(void) {
    bench *b = bench_new(&buffer, 5);
    bench_volts(b, PIN_VCC, 1.7);
    input(b, NH_HIGH, 3.3);
    bench_power(b, true);
    bench_run(b, 3 * NH_MS);
    bench_volts(b, PIN_VCC, 5);
    bench_run(b, 20 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1.35e-3 * 1.7 / 2.1 + 1e-6, 1e-9);
    bench_volts(b, PIN_VCC, 4.5);
    bench_run(b, 40 * NH_MS);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1.35e-3 * 1.2 / 2.1 + 1e-6, 1e-9);
    bench_free(b);
}

static void starts_with_the_level_it_finds(void) {
    bench *b = bench_new(&buffer, 5);
    bench_volts(b, PIN_VCC, 5);
    input(b, NH_HIGH, 5);
    CHECK(bench_drives(b, PIN_Y) == NH_Z);
    bench_power(b, true);
    CHECK(bench_drives(b, PIN_Y) == NH_HIGH);
    CHECK_NEAR(bench_load(b, PIN_VCC), 1e-6, 1e-9);
    bench_power(b, false);
    CHECK(bench_drives(b, PIN_Y) == NH_Z && bench_load(b, PIN_VCC) == 0);
    bench_free(b);
}

int main(void) {
    follows_after_its_delay();
    swallows_what_is_shorter_than_its_delay();
    passes_800_kilohertz();
    draws_more_when_the_input_is_only_half_high();
    looks_at_the_input_when_it_has_settled();
    follows_the_supply();
    starts_with_the_level_it_finds();
    return 0;
}
