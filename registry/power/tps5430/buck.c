/* TPS5430: 500 kHz, loop inside, diode outside, hiccup. Typical values of SLVS632H. */
#define PIN_SW PIN_PH
#define CONVERTER_FB PIN_VSENSE
#define CONVERTER_EN PIN_ENA
#define CONVERTER_DIODE 0.38
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 500e3,
    .every = 1,
    .volts = 1.221,
    .gain = 102, /* 18 kHz with 220 uF at 5 V */
    .lag = 60e-6,
    .henries = 15e-6,
    .most = 5,
    .least = 0.1,
    .rise = 8e-3,
    .too_much = 1.125,
    .enough = 1.12,
    .patience = 0.2e-3,
    .rest = 16e-3,
    .shortest = 150e-9,
    .widest = 0.89,
    .quiet = 3e-3,
    .off = 18e-6,
    .transition = 20e-9, /* 0.01 times input voltage and current */
    .charge = 14e-9,     /* 10 mA in all */
    .high = 0.105,
    .low = 0.035,
    .pull = 0.6e6,
    .pull_more = 0.6e6,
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
