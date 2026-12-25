/* K7805-1000R3: 5 V from a coil, a switch and a loop in one box. Numbers of the V1.00 pages, see package.nhl. */
#define CONVERTER_FB PIN_VOUT
/* Before the first pulse both ends of the coil have the voltage of the output. */
#define PIN_SW PIN_VOUT
/* The resistor from the middle of the switches to GND. */
#define CONVERTER_NODE_VOLTS(p) (nh_amps(p, ELEMENT_NODE_VOLTS) * 10e6)
#define CONVERTER_EN PIN_VIN
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 500e3,
    .every = 1,
    .volts = 5,
    .gain = 6,
    .lag = 60e-6,
    .henries = 15e-6,
    .most = 2.5,
    .rise = 2e-3,
    .too_much = 1.05,
    .enough = 1.03,
    .shortest = 100e-9,
    .widest = 0.95,
    .quiet = 100e-6,
    .transition = 36e-9,
    .high = 0.100,
    .low = 0.100,
};

/* Nothing but its supply switches it. */
static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    converter_state *s = state;
    s->drawn = -1;
    converter_stop(p, &NUMBERS, s);
    converter_begin(p, &NUMBERS, s);
}
static void wake(nh_part *p, void *state) {
    converter_wake(p, &NUMBERS, state);
}

const nh_model buck = {
    .name = "buck",
    .state_size = sizeof(converter_state),
    .power = power,
    .wake = wake,
};
