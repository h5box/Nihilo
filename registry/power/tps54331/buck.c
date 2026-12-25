/* TPS54331: 570 kHz, peak current mode with the network outside, diode outside. Typical values of SLVS839B. */
#define PIN_SW PIN_PH
#define CONVERTER_FB PIN_VSENSE
#define CONVERTER_COMP PIN_COMP
#define CONVERTER_SS PIN_SS
#define CONVERTER_SS_OHMS 2e3
#define CONVERTER_DIODE 0.38
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 570e3,
    .every = 1,
    .volts = 0.8,
    .henries = 6.8e-6,
    .most = 5.8,
    .too_much = 1.09,
    .enough = 1.07,
    .shortest = 105e-9,
    .widest = 0.93,
    .quiet = 110e-6,
    .off = 1e-6,
    .transition = 15e-9,
    .charge = 6e-9,
    .high = 0.075,
    .low = 0.05,
    .pull = 2.75e6,
    .pull_more = 0.69e6,
    .amplifier = 800,
    .amplifier_ohms = 8.7e6,
    .hurry = 76e-3, /* 7 uA */
    .comp_low = 0.5,
    .comp_none = 0.4867, /* 160 mA at 0.5 V */
    .comp_amps = 12,
    .slow = 2e-6,
};

typedef struct chip {
    converter_state control;
    double hertz;
    int slower; /* so many times; 0: not known yet */
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    return k;
}

/* Table 2: slower while the output is too low, so that the coil can lose what it got. */
static bool time_pulses(nh_part *p, chip *c) {
    int slower = converter_slower(nh_volts(p, PIN_VSENSE) / NUMBERS.volts, c->slower);
    if (slower == c->slower || c->control.first)
        return false;
    c->slower = slower;
    c->hertz = NUMBERS.hertz / slower;
    converter_numbers k = numbers(c);
    converter_paces(p, &k, &c->control);
    return true;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on) {
        c->hertz = NUMBERS.hertz;
        c->slower = 0;
    }
    converter_numbers k = numbers(c);
    converter_power(p, &k, &c->control, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->control.phase == CONVERTER_RUNS && !c->control.half && time_pulses(p, c))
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
