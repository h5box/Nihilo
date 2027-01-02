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
    .pull = 2.8e6,
    .pull_more = 0.61e6,
};
/* Behind the pin, and 0.5 V: see `timer`. An estimate, as large as the usual resistors: with far less the last digits
 * of the voltage would decide the frequency. */
#define RT_VOLTS 0.5
#define RT_OHMS 22e3
#define SLOWEST 200e3
#define FASTEST 2.5e6

typedef struct chip {
    converter_state control;
    double full, hertz; /* what the resistor says, and what it is */
    int slower;         /* so many times; 0: not known yet */
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    /* The loop inside is made for the full frequency. That it is as much slower as the pulses are is an estimate: as
     * quick as before it could not be stable with an eighth of them. */
    if (c->slower > 1) {
        k.gain /= c->slower;
        k.lag *= c->slower;
    }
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
