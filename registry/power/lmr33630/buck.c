/* LMR33630A: 400 kHz, peak current mode, pulse skipping, hiccup. Typical values of SNVSAN3. */
#define CONVERTER_GOOD PIN_PG
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 400e3,
    .every = 1,
    .volts = 1,
    .gain = 100,
    .lag = 60e-6,
    .henries = 8e-6,
    .most = 4.5,
    .most_after = 3.5,
    .least = 0.345,
    .pulses = 1,
    .rise = 4e-3,
    .patience = 50e-6,
    .lost = 0.4,
    .grace = 20e-3,
    .rest = 94e-3,
    .shortest = 75e-9,
    .widest = 0.98,
    .good = {0.92, 0.94, 1.05, 1.07},
    .quiet = 24e-6,
    .off = 5e-6,
    .transition = 18e-9,
    .charge = 16e-9,
    .high = 0.09,
    .low = 0.061,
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
