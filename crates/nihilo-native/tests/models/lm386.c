/* LM386 against HGSEMI's sheet, V1.3, pages 2 to 4. The test is the circuit around it: capacitors are taken for
 * wires to tones and for nothing to direct current, the loudspeaker is at ground behind one of them. */
#include "bench.h"
#include "tone.h"

#include <stdio.h>

#include <string.h>

extern const nh_model lm386;

#define STEP (20 * NH_US)
enum { VOUT, GAIN1, GAIN8, EL, NODES }; /* unknown voltages */

typedef struct {
    double vs, bypass;   /* V; the latter is held by a capacitor */
    double between;      /* ohm in series with a capacitor from pin 1 to pin 8, or 0 for nothing there */
    double load;         /* ohm behind a capacitor, or 0 for none */
    double charge, bias; /* V at both capacitors */
} circuit;

/* Currents of a resistor or source between two nodes, or from a node to a fixed voltage. */
typedef struct {
    double g[NODES][NODES + 1];
} equations;
static void to_volts(equations *e, int a, double ohms, double volts) {
    e->g[a][a] += 1 / ohms;
    e->g[a][NODES] += volts / ohms;
}
static void between(equations *e, int a, int b, double ohms, double volts) {
    to_volts(e, a, ohms, volts);
    to_volts(e, b, ohms, -volts);
    e->g[a][b] -= 1 / ohms;
    e->g[b][a] -= 1 / ohms;
}
static void solve(equations *e, double *v) {
    for (int c = 0; c < NODES; c++)
        for (int r = 0; r < NODES; r++) {
            double f = e->g[r][c] / e->g[c][c];
            for (int k = c; r != c && k <= NODES; k++)
                e->g[r][k] -= f * e->g[c][k];
        }
    for (int c = 0; c < NODES; c++)
        v[c] = e->g[c][NODES] / e->g[c][c];
}

static double told(bench *b, int what) {
    double v = bench_tuned(b, what);
    return isnan(v) ? 0 : v;
}

/* One step; the voltage of the output. */
static double step(bench *b, const circuit *c, double in) {
    double v[NODES];
    equations e;
    memset(&e, 0, sizeof e);
    to_volts(&e, EL, 15e3, c->bypass);
    to_volts(&e, EL, 1, told(b, ELEM_LEFT_VOLTS));
    to_volts(&e, GAIN1, 1, told(b, ELEM_RIGHT_VOLTS));
    to_volts(&e, VOUT, 1.1, told(b, ELEM_OUT_VOLTS));
    between(&e, EL, GAIN8, 150, 0);
    between(&e, GAIN8, GAIN1, 1350, 0);
    between(&e, VOUT, GAIN1, 15e3, 0);
    if (c->between)
        between(&e, GAIN1, GAIN8, c->between, c->bias);
    if (c->load)
        to_volts(&e, VOUT, c->load, c->charge);
    solve(&e, v);
    bench_volts(b, PIN_INP, in);
    bench_volts(b, PIN_INN, 0);
    bench_amps(b, ELEMENT_R2, (c->bypass - v[EL]) / 15e3);
    bench_amps(b, ELEMENT_R3, (v[EL] - v[GAIN8]) / 150);
    bench_amps(b, ELEMENT_RIGHT, v[GAIN1] - told(b, ELEM_RIGHT_VOLTS));
    bench_amps(b, ELEMENT_ON, (told(b, ELEM_OUT_VOLTS) - v[VOUT]) / 1.1);
    bench_run(b, bench_now(b) + STEP);
    return v[VOUT];
}

static bench *resting(circuit *c) {
    bench *b = bench_new(&lm386, 8);
    bench_volts(b, PIN_VS, c->vs);
    bench_power(b, true);
    double out = 0, ohms = c->load, bridge = c->between;
    c->load = c->between = 0;
    /* The two resistors from the supply to the emitters: the capacitor holds what is between them. */
    c->bypass = (c->vs + 1.3) / 2;
    for (int i = 0; i < 400; i++)
        out = step(b, c, 0);
    c->load = ohms;
    c->between = bridge;
    c->charge = out;
    /* Between the two pins there is what the resistors make of the two emitters, which are at the same voltage. */
    c->bias = 0;
    return b;
}

typedef struct {
    double watts, distortion, peak;
} heard;
static heard play(circuit c, double in) {
    bench *b = resting(&c);
    tone t = {0};
    enum { STEPS = 1000, PERIODS = 5 }; /* of 250 Hz */
    for (int i = -1000; i < STEPS; i++) {
        double turns = (double)i * PERIODS / STEPS, out = step(b, &c, in * sin(TURN * turns));
        if (i >= 0)
            tone_add(&t, turns, out - c.charge);
    }
    CHECK(bench_faults(b) == 0);
    bench_free(b);
    return (heard){c.load ? tone_watts(&t, c.load) : 0, tone_distortion(&t), tone_peak(&t)};
}

static void rests_in_the_middle(void) {
    for (double vs = 4; vs <= 12; vs += 2) {
        circuit c = {.vs = vs, .load = 8};
        bench *b = resting(&c);
        /* "Self-centering": by the resistors of its circuit half of what is above the two diodes, so it rests one
         * diode above the middle. */
        CHECK_NEAR(c.charge, vs / 2 + 0.65, 0.02);
        /* "Quiescent Current": 4 mA at 6 V, 8 at most. */
        CHECK(bench_load(b, PIN_VS) > 3e-3 && bench_load(b, PIN_VS) < 5.5e-3);
        bench_free(b);
    }
}

static void amplifies(void) {
    circuit c = {.vs = 6};
    CHECK_NEAR(20 * log10(play(c, 10e-3).peak / 10e-3), 26, 0.5); /* 21 times: the resistor of the feedback adds one */
    /* 10 uF between pins 1 and 8. */
    c.between = 1e-3;
    CHECK_NEAR(20 * log10(play(c, 1e-3).peak / 1e-3), 46, 0.5);
    /* 1.2 kohm in series: the resistors of page 2 make it 39 times. The sheet's heading over that circuit says 50. */
    c.between = 1.2e3;
    CHECK_NEAR(play(c, 5e-3).peak / 5e-3, 1 + 30e3 / (150 + 1 / (1 / 1350.0 + 1 / 1200.0)), 0.5);
}

/* "Output Power" with 10 % of distortion, least and typical. */
static void as_loud_as_the_table(void) {
    static const struct {
        double vs, ohms, least, typical;
    } ROWS[] = {{6, 8, 0.250, 0.325}, {9, 8, 0.5, 0.7}};
    for (int i = 0; i < 2; i++) {
        circuit c = {.vs = ROWS[i].vs, .load = ROWS[i].ohms};
        double low = 0.01, high = 0.4;
        for (int k = 0; k < 25; k++) {
            double middle = (low + high) / 2;
            *(play(c, middle).distortion < 0.10 ? &low : &high) = middle;
        }
        double watts = play(c, low).watts;
        printf("%g V: %.3f W, table %.3f to %.3f\n", c.vs, watts, ROWS[i].least, ROWS[i].typical);
        CHECK(watts >= ROWS[i].least && watts <= 1.15 * ROWS[i].typical);
    }
}

int main(void) {
    rests_in_the_middle();
    amplifies();
    as_loud_as_the_table();
    return 0;
}
