/* MP1584: frequency set by a resistor, peak current mode with the network outside, diode outside.
 * Typical values of MP1584 Rev. 1.0. */
#define CONVERTER_COMP PIN_COMP
#define CONVERTER_DIODE 0.38
#include "model/converter/converter.h"
#include "nh_math.h"

static const converter_numbers NUMBERS = {
    .hertz = 500e3,
    .every = 1,
    .volts = 0.8,
    .henries = 10e-6,
    .most = 4.7,
    .rise = 1.5e-3,
    .swift = 0.75,
    .shortest = 100e-9,
    .widest = 0.95,
    .quiet = 100e-6,
    .off = 12e-6,
    .transition = 12e-9,
    .charge = 5e-9,
    .high = 0.150,
    .low = 0.035,
    .pull = 2.5e6,
    .pull_more = 2.5e6,
    .amplifier = 200,
    .amplifier_ohms = 3.33e6,
    .hurry = 0.167, /* some 10 uA, an estimate: the sheet has 60 uA/V, and 5 uA only as a minimum */
    .comp_low = 0.9,
    .comp_none = 0.88,
    .comp_amps = 9,
};
/* Behind the pin, and 0.5 V: see `timer`. */
#define FREQ_VOLTS 0.5
#define FREQ_OHMS 1e3
#define SLOWEST 100e3
#define FASTEST 1.5e6
/* The shortest pause in a period. */
#define PAUSE 100e-9

typedef struct chip {
    converter_state control;
    double full, hertz; /* what the resistor says, and what it is */
    int slower;         /* so many times; 0: not known yet */
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    k.widest = 1 - PAUSE * c->hertz;
    return k;
}

/* Page 9: kohm are 180000 over the 1.1th power of kHz. */
static double resistor_says(nh_part *p) {
    double at = nh_volts(p, PIN_FREQ);
    if (at < 1e-3 || at > 0.9999 * FREQ_VOLTS)
        return at < 1e-3 ? FASTEST : SLOWEST;
    double kohm = FREQ_OHMS * at / (FREQ_VOLTS - at) / 1e3;
    return converter_between(1e3 * nh_exp(nh_log(180000 / kohm) / 1.1), SLOWEST, FASTEST);
}

/* Slower while the output is too low, so that the coil can lose what it got. */
static bool time_pulses(nh_part *p, chip *c) {
    int slower = converter_slower(nh_volts(p, PIN_FB) / NUMBERS.volts, c->slower);
    if (slower == c->slower || c->control.first)
        return false;
    c->slower = slower;
    c->hertz = c->full / slower;
    converter_numbers k = numbers(c);
    converter_paces(p, &k, &c->control);
    return true;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on) {
        c->hertz = NUMBERS.hertz;
        c->slower = 0;
    }
    converter_numbers k = numbers(c);
    converter_power(p, &k, &c->control, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->full == 0)
        c->full = resistor_says(p);
    if (!c->control.half && time_pulses(p, c))
        return;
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
