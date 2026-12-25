/* TPS563201: some 580 kHz from an adaptive on-time, pulse skipping, hiccup. Typical values of SLVSD90. */
#define CONVERTER_FB PIN_VFB
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 580e3,
    .every = 1,
    .volts = 0.768,
    .gain = 80,
    .lag = 100e-6,
    .henries = 3.3e-6,
    .most = 0,
    .most_after = 3.65,
    .pulses = 1,
    .rise = 1e-3,
    .patience = 24e-6,
    .lost = 0.65,
    .grace = 1.8e-3,
    .rest = 15e-3,
    .shortest = 0,
    .widest = 1 - 220e-9 * 580e3,
    .quiet = 380e-6,
    .off = 1e-6,
    .transition = 26e-9,
    .charge = 6.5e-9,
    .high = 0.09,
    .low = 0.052,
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
