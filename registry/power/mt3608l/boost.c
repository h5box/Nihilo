/* MT3608L: 1.2 MHz, peak current mode, diode outside. Typical values of its data sheet, v1.3.1. */
#include "model/boost/boost_diode.h"

static const boost_numbers NUMBERS = {
    .hertz = 1.2e6,
    .volts = 0.6,
    .gain = 30,
    .lag = 40e-6,
    .henries = 4.7e-6,
    .most = 2.5,
    .least = 0.1,
    .widest = 0.9,
    .rise = 1e-3,
    .diode = 0.35,
    .too_much = 20.35,
    .quiet = 100e-6,
    .off = 0.1e-6,
    .running = 0.9e-3,
    .transition = 10e-9,
};
/* Behind the pin: see `program`. 48000 V over the resistor are the limit, and nothing below 19 kohm more. */
#define OC_VOLTS 0.6
#define OC_OHMS 10e3

typedef struct chip {
    boost_state control;
    double most;
} chip;

static double resistor_says(nh_part *p) {
    double at = nh_volts(p, PIN_OC);
    if (at > 0.99 * OC_VOLTS)
        return NUMBERS.most;
    double amps = 48000 * (OC_VOLTS - at) / (OC_OHMS * (at > 1e-3 ? at : 1e-3));
    return amps < NUMBERS.most ? amps : NUMBERS.most;
}

static boost_numbers numbers(const chip *c) {
    boost_numbers k = NUMBERS;
    if (c->most > 0)
        k.most = c->most;
    return k;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    c->most = 0;
    boost_numbers k = numbers(c);
    boost_power(p, &k, &c->control, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->most == 0)
        c->most = resistor_says(p);
    boost_numbers k = numbers(c);
    boost_wake(p, &k, &c->control);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    boost_numbers k = numbers(c);
    boost_edge(p, &k, &c->control, pin, high);
}

const nh_model boost = {
    .name = "boost",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
