/* TI LMR51606XDBVR: 4..65 V, 600 mA, 400 kHz PFM synchronous buck with hiccup. Typical values of SLUSEY1B. */
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 400e3,
    .every = 1,
    .volts = 0.8,
    .gain = 25,
    .lag = 60e-6,
    .henries = 33e-6,
    .most = 1.1,
    .most_after = 0.8,
    .least = 0.165,
    .pulses = 1,
    .rise = 2.3e-3,
    .patience = 200e-6,
    .lost = 0.4,
    .grace = 33e-3,
    .rest = 150e-3,
    .shortest = 80e-9,
    .widest = 0.98,
    .quiet = 26.5e-6,
    .off = 0.8e-6,
    .transition = 20e-9, /* Estimate for 65 V switching edges */
    .charge = 6e-9,      /* Estimate for internal gate charge per period */
    .high = 0.7,
    .low = 0.36,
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

const nh_model lmr51606_model = {
    .name = "lmr51606",
    .state_size = sizeof(converter_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
