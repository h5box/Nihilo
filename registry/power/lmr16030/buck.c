/* LMR16030P: frequency set by a resistor, peak current mode with the loop inside, diode outside.
 * Typical values of SNVSAH9A. */
#define CONVERTER_DIODE 0.5
#define CONVERTER_GOOD PIN_PGOOD
#include "model/converter/converter.h"
#include "nh_math.h"

static const converter_numbers NUMBERS = {
    .hertz = 500e3,
    .every = 1,
    .volts = 0.75,
    .gain = 78,
    .lag = 30e-6,
    .henries = 8.2e-6,
    .most = 4.75,
    .least = 0.3,
    .rise = 5e-3, /* 4 ms from 10 to 90 % */
    .too_much = 1.09,
    .enough = 1.07,
    .shortest = 90e-9,
    .widest = 0.97,
    .good = {0.92, 0.94, 1.07, 1.09},
    .quiet = 40e-6,
    .off = 1e-6,
    .transition = 14e-9,
    .charge = 4e-9,
    .high = 0.155,
    .low = 0.035,
    .pull = 2.8e6,
    .pull_more = 0.61e6,
};
/* Behind the pin, and 0.5 V: see `timer`. */
#define RT_VOLTS 0.5
#define RT_OHMS 1e3
#define SLOWEST 200e3
#define FASTEST 2.5e6

typedef struct chip {
    converter_state control;
    double full, hertz; /* what the resistor says, and what it is */
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    return k;
}

/* Equation 5: kohm are 42904 over the 1.088th power of kHz. */
static double resistor_says(nh_part *p) {
    double at = nh_volts(p, PIN_RT_SYNC);
    if (at < 1e-3 || at > 0.999 * RT_VOLTS)
        return at < 1e-3 ? FASTEST : SLOWEST;
    double kohm = RT_OHMS * at / (RT_VOLTS - at) / 1e3;
    return converter_between(1e3 * nh_exp(nh_log(42904 / kohm) / 1.088), SLOWEST, FASTEST);
}

/* Figure 6: slower while the output is too low, so that the coil can lose what it got. */
static void time_pulses(nh_part *p, chip *c) {
    double back = nh_volts(p, PIN_FB) / NUMBERS.volts;
    double wanted = c->full / (back >= 0.75 ? 1 : back >= 0.5 ? 2 : back >= 0.25 ? 4 : 8);
    if (wanted == c->hertz || c->control.first)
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
    if (c->full == 0)
        c->full = resistor_says(p);
    if (!c->control.half)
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
