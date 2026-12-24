/* PAM8302A against its datasheet DS41333, revision 6, page 3. The test is the circuit around it: a loudspeaker
 * between the outputs, a source behind a capacitor at INP, and INN at ground behind another. */
#include "bench.h"
#include "tone.h"

#include <stdio.h>

extern const nh_model pam8302a;

#define STEP (16 * NH_US)
enum { PERIODS = 8, STEPS = 500 }; /* of 1 kHz */

typedef struct {
    double watts, distortion, peak, supply_amps;
} heard;

static bench *supplied(double volts, bool awake) {
    bench *b = bench_new(&pam8302a, 8);
    bench_volts(b, PIN_VDD, volts);
    bench_wire(b, PIN_SD, awake ? NH_HIGH : NH_LOW);
    bench_power(b, true);
    return b;
}
/* Through a loudspeaker and what the two outputs have themselves: 0.51 ohm of the source, 15 mohm of the switch. */
static double amps(bench *b, double ohms) {
    if (bench_tuned(b, ELEM_ONP_CLOSED) != 1)
        return 0;
    return (bench_tuned(b, ELEM_HALFP_VOLTS) - bench_tuned(b, ELEM_HALFN_VOLTS)) / (ohms + 2 * 0.525);
}
static void step(bench *b, double in, double ohms, double *out) {
    bench_amps(b, ELEMENT_RIP, in / 10e3);
    bench_amps(b, ELEMENT_RIN, 0);
    double i = amps(b, ohms);
    bench_amps(b, ELEMENT_ONP, i);
    bench_amps(b, ELEMENT_ONN, -i);
    bench_run(b, bench_now(b) + STEP);
    *out = amps(b, ohms) * ohms;
}
static heard play(double volts, double ohms, double in) {
    bench *b = supplied(volts, true);
    tone t = {0};
    double out, supply = 0;
    for (int i = -100; i < STEPS; i++) {
        double turns = (double)i * PERIODS / STEPS;
        step(b, in * sin(TURN * turns), ohms, &out);
        if (i < 0)
            continue;
        tone_add(&t, turns, out);
        supply += bench_load(b, PIN_VDD) / STEPS;
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return (heard){tone_watts(&t, ohms), tone_distortion(&t), tone_peak(&t), supply};
}
/* As loud as it gets with so much distortion. */
static heard with_distortion(double volts, double ohms, double distortion) {
    double low = 0.05, high = 2;
    for (int i = 0; i < 30; i++) {
        double middle = (low + high) / 2;
        *(play(volts, ohms, middle).distortion < distortion ? &low : &high) = middle;
    }
    return play(volts, ohms, low);
}

static void amplifies(void) {
    heard h = play(5, 8, 0.1);
    /* 23.5 dB, less what the outputs keep. */
    CHECK_NEAR(20 * log10(h.peak * 9.05 / 8 / 0.1), 23.5, 0.1);
    CHECK(h.distortion < 0.0035);
}

static void as_loud_as_the_table(void) {
    static const struct {
        double ohms, volts, distortion, watts;
    } ROWS[] = {{4, 5, 0.10, 2.50}, {4, 3.6, 0.10, 1.25}, {4, 5, 0.01, 2.00}, {4, 3.6, 0.01, 0.95},
                {8, 5, 0.10, 1.50}, {8, 3.6, 0.10, 0.80}, {8, 5, 0.01, 1.30}, {8, 3.6, 0.01, 0.65}};
    for (int i = 0; i < 8; i++) {
        heard h = with_distortion(ROWS[i].volts, ROWS[i].ohms, ROWS[i].distortion);
        printf("%g ohm %g V %g: %.3f W, table %.3f\n", ROWS[i].ohms, ROWS[i].volts, ROWS[i].distortion, h.watts,
               ROWS[i].watts);
        CHECK_NEAR(h.watts, ROWS[i].watts, 0.15 * ROWS[i].watts);
        double efficiency = h.watts / (ROWS[i].volts * h.supply_amps);
        if (ROWS[i].ohms == 8)
            CHECK(efficiency > 0.83 && efficiency < 0.9);
    }
}

static void rests_and_sleeps(void) {
    double out;
    bench *b = supplied(5, false);
    step(b, 0.1, 8, &out);
    CHECK(out == 0 && bench_tuned(b, ELEM_ONN_CLOSED) == 0);
    CHECK_NEAR(bench_load(b, PIN_VDD), 1e-6, 1e-9);
    bench_wire(b, PIN_SD, NH_HIGH);
    for (int i = 0; i < 10; i++)
        step(b, 0, 8, &out);
    CHECK_NEAR(out, 0, 1e-3);
    CHECK_NEAR(bench_load(b, PIN_VDD), 4e-3, 1e-5);
    CHECK_NEAR(bench_tuned(b, ELEM_HALFP_VOLTS), 2.5, 2e-3);
    bench_wire(b, PIN_SD, NH_LOW);
    CHECK(bench_tuned(b, ELEM_ONP_CLOSED) == 0 && bench_load(b, PIN_VDD) < 1.1e-6);
    bench_free(b);
}

/* A wire across the outputs: it goes off, and tries again. */
static void bears_a_short(void) {
    bench *b = supplied(5, true);
    double out;
    int off = 0, on = 0;
    for (int i = 0; i < 5000; i++) {
        step(b, 0.5, 0.01, &out);
        bool runs = bench_tuned(b, ELEM_ONP_CLOSED) == 1;
        off += !runs;
        on += runs;
    }
    CHECK(on > 5 && off > 50 * on && bench_faults(b) == 0);
    for (int i = 0; i < 700; i++)
        step(b, 0, 8, &out);
    CHECK(bench_tuned(b, ELEM_ONP_CLOSED) == 1);
    bench_free(b);
}

/* An output that something else holds, with less than the protection against a short sees: it goes off at 135 C and
 * comes back 30 K cooler, "Over Temperature Protection". 1.5 A in 0.525 ohm are 1.2 W, 213 K at 180 K/W. */
static void bears_heat(void) {
    bench *b = supplied(5, true);
    int off = 0, on = 0, turns = 0;
    bool was = true;
    for (int i = 0; i < 125000; i++) { /* 2 s */
        bool runs = bench_tuned(b, ELEM_ONP_CLOSED) == 1;
        bench_amps(b, ELEMENT_ONP, runs ? 1.5 : 0);
        bench_amps(b, ELEMENT_ONN, 0);
        bench_run(b, bench_now(b) + STEP);
        off += !runs;
        on += runs;
        turns += was != runs;
        was = runs;
    }
    /* In the mean it is as warm as between the two limits, 95 K more than 25 C: 45 % of the time. */
    CHECK(turns > 10 && bench_faults(b) == 0);
    CHECK_NEAR((double)on / (on + off), 95.0 / 213, 0.06);
    bench_free(b);
}

int main(void) {
    bears_heat();
    amplifies();
    as_loud_as_the_table();
    rests_and_sleeps();
    bears_a_short();
    return 0;
}
