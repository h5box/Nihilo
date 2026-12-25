/* TLV62569: 1.5 MHz, peak current limit, pulse skipping, no hiccup. Typical values of SLVSDG1C. */
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 1.5e6,
    .every = 1,
    .volts = 0.6,
    .gain = 20,
    .lag = 20e-6,
    .henries = 2.2e-6,
    .most = 3,
    .pulses = 2,
    .rise = 800e-6,
    .widest = 1,
    .quiet = 35e-6,
    .off = 0.1e-6,
    .transition = 4e-9,
    .charge = 6e-9,
    .high = 0.095,
    .low = 0.055,
};

static void power(nh_part *p, void *state, bool on) {
    converter_power(p, &NUMBERS, state, on);
}
static void wake(nh_part *p, void *state) {
    converter_wake(p, &NUMBERS, state);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    converter_edge(p, &NUMBERS, state, pin, high);
}

const nh_model buck = {
    .name = "buck",
    .state_size = sizeof(converter_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
