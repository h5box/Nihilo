/* TPS54202: 500 kHz, peak current mode, pulse skipping, hiccup. Typical values of SLVSD26A. */
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 500e3,
    .every = 1,
    .volts = 0.596,
    .gain = 49,
    .lag = 66e-6,
    .henries = 15e-6,
    .most = 3.2,
    .most_after = 3,
    .least = 0.15,
    .pulses = 2,
    .rise = 5e-3,
    .too_much = 1.08,
    .enough = 1.04,
    .patience = 512 / 500e3,
    .rest = 16384 / 500e3,
    .shortest = 110e-9,
    .widest = 1,
    .quiet = 45e-6,
    .off = 2e-6,
    .transition = 23e-9,
    .charge = 3.4e-9,
    .high = 0.143,
    .low = 0.073,
    .pull = 4e6,
    .pull_more = 1.24e6,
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
