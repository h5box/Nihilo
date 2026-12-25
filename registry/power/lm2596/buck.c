/* LM2596-5.0: 150 kHz, loop inside, diode outside. Typical values of its data sheet, SNVS124C. */
#define PIN_SW PIN_OUTPUT
#define CONVERTER_FB PIN_FEEDBACK
#define CONVERTER_EN PIN_ON_OFF
#define CONVERTER_EN_LEVEL false
#define CONVERTER_DIODE 0.38
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 150e3,
    .every = 1,
    .volts = 5.0,
    .gain = 11, /* 8 kHz with the 220 uF of figure 20 */
    .lag = 100e-6,
    .henries = 68e-6,
    .most = 4.5,
    .least = 0.1,
    .shortest = 300e-9,
    .widest = 1,
    .quiet = 5e-3,
    .off = 80e-6,
    .transition = 150e-9,
    .high = 0.135,
    .low = 0.035,
};
#define SLOW 50e3 /* an estimate */

typedef struct chip {
    converter_state control;
    double hertz;
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    return k;
}

/* Slower while the output is too low, so that the coil can lose what it got. */
static bool time_pulses(nh_part *p, chip *c) {
    double back = nh_volts(p, PIN_FEEDBACK) / NUMBERS.volts;
    double wanted = back >= 0.5 - (c->hertz == SLOW ? 0 : CONVERTER_STEP_BACK) ? NUMBERS.hertz : SLOW;
    if (wanted == c->hertz || c->control.first)
        return false;
    c->hertz = wanted;
    converter_numbers k = numbers(c);
    converter_paces(p, &k, &c->control);
    return true;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on)
        c->hertz = NUMBERS.hertz;
    converter_numbers k = numbers(c);
    converter_power(p, &k, &c->control, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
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
