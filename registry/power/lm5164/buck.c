/* LM5164: the on-time set by a resistor, pulse skipping, cycle-by-cycle limit. Typical values of SNVSAU4A. */
#define CONVERTER_GOOD PIN_PGOOD
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 300e3,
    .every = 1,
    .volts = 1.2,
    .gain = 30,
    .lag = 60e-6,
    .henries = 68e-6,
    .most = 1.5,
    .most_after = 1.2,
    .least = 0,
    .pulses = 1,
    .rise = 3e-3,
    .shortest = 50e-9,
    .widest = 0.985, /* 50 ns are left at 300 kHz */
    .good = {0.90, 0.95, 10, 10},
    .quiet = 10.5e-6,
    .off = 3e-6,
    .transition = 33e-9,
    .charge = 10e-9,
    .high = 0.72,
    .low = 0.335,
};
#define RON_OHMS 100e3   /* behind the pin, and 1 V */
#define HERTZ_OHMS 2.5e9 /* for each volt at the output */
#define SLOWEST 100e3
#define FASTEST 1e6

typedef struct chip {
    converter_state control;
    double hertz, ohms;
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    return k;
}

static void measure(nh_part *p, chip *c) {
    double at = nh_volts(p, PIN_RON);
    c->ohms = at < 0.999 ? RON_OHMS * at / (1 - at) : 1e8;
}

/* A new frequency for a new output voltage, in steps, for each one is a new circuit to the solver. Not in the first
 * pulse after a pause, for that one measures the coil. */
static void time_pulses(nh_part *p, chip *c) {
    double wanted = c->ohms > 1 ? c->control.against * HERTZ_OHMS / c->ohms : FASTEST;
    wanted = wanted < SLOWEST ? SLOWEST : wanted > FASTEST ? FASTEST : wanted;
    double change = wanted / c->hertz;
    if (c->control.first || (change > 0.9 && change < 1.1))
        return;
    c->hertz = wanted;
    c->control.share = -1; /* the last period says nothing about the next */
    nh_tune(p, ELEM_STAGE_HERTZ, wanted);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on)
        c->hertz = NUMBERS.hertz;
    converter_numbers k = numbers(c);
    converter_power(p, &k, &c->control, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    measure(p, c);
    if (c->control.phase == CONVERTER_RUNS)
        time_pulses(p, c);
    converter_numbers k = numbers(c);
    converter_wake(p, &k, &c->control);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    converter_numbers k = numbers(c);
    converter_edge(p, &k, &c->control, pin, high);
}

const nh_model buck = {
    .name = "buck",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
