/* SY8089A: 1 MHz, peak current limit, pulse skipping, hiccup. Typical values of AN_SY8089/A Rev. 0.9A. */
#define PIN_SW PIN_LX
#define PIN_VIN PIN_IN
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 1e6,
    .every = 1,
    .volts = 0.6,
    .gain = 70,
    .lag = 20e-6,
    .henries = 2.2e-6,
    .most = 3.5,
    .patience = 2.2e-3,
    .lost = 0.4,
    .grace = 1.2e-3,
    .rest = 4e-3,
    .rise = 1.2e-3,
    .shortest = 75e-9,
    .widest = 1,
    .quiet = 55e-6,
    .off = 0.1e-6,
    .transition = 5e-9,
    .charge = 2e-9,
    .high = 0.105,
    .low = 0.075,
};
/* In a short. */
#define FOLDED_HERTZ 0.3e6
#define FOLDED_AMPS 3.0
#define DISCHARGE_OHMS 50.0

typedef struct chip {
    converter_state control;
    bool folded;
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    if (c->folded) {
        k.hertz = FOLDED_HERTZ;
        k.most = FOLDED_AMPS;
    }
    return k;
}

static void fold(nh_part *p, chip *c, bool folded) {
    if (c->folded == folded)
        return;
    c->folded = folded;
    c->control.share = -1; /* the last period says nothing about the next */
    nh_tune(p, ELEM_STAGE_HERTZ, folded ? FOLDED_HERTZ : NUMBERS.hertz);
}

static void empty_output(nh_part *p, const chip *c, bool powered) {
    nh_tune(p, ELEM_DISCHARGE_OHMS, powered && c->control.phase == CONVERTER_OFF ? DISCHARGE_OHMS : 1e6);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    c->folded = false;
    nh_tune(p, ELEM_STAGE_HERTZ, NUMBERS.hertz);
    converter_power(p, &NUMBERS, &c->control, on);
    empty_output(p, c, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->control.half && !c->control.first) {
        bool begun = converter_seconds(c->control.start, nh_now(p)) >= NUMBERS.grace;
        fold(p, c, begun && nh_volts(p, PIN_FB) < NUMBERS.lost * NUMBERS.volts);
    }
    converter_numbers k = numbers(c);
    converter_wake(p, &k, &c->control);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    converter_numbers k = numbers(c);
    converter_edge(p, &k, &c->control, pin, high);
    if (pin == PIN_EN)
        empty_output(p, c, true);
}

const nh_model buck = {
    .name = "buck",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
