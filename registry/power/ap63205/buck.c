/* AP63205: 1.1 MHz, peak current mode, pulse skipping, hiccup. Typical values of DS41326. */
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 1.1e6,
    .every = 2,
    .volts = 5,
    .gain = 5,
    .lag = 137e-6,
    .henries = 4.7e-6,
    .most = 2.8,
    .most_after = 3.2,
    .least = 0.225,
    .pulses = 1,
    .rise = 4e-3,
    .patience = 2e-3,
    .rest = 16e-3,
    .shortest = 80e-9,
    .widest = 1,
    .quiet = 22e-6,
    .off = 1e-6,
    .transition = 10e-9,
    .charge = 4.7e-9,
    .high = 0.12,
    .low = 0.063,
    .pull = 1.9e6,
    .pull_more = 510e3,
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
