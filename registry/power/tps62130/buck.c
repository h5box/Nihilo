/* TPS62130: 2.5 or 1.25 MHz, peak current limit, power save mode, tracking. Typical values of SLVSAG7F. */
#define PIN_VIN PIN_PVIN
#define CONVERTER_GOOD PIN_PG
#define CONVERTER_SS PIN_SS
#define CONVERTER_SS_OHMS 2e3
#define CONVERTER_SS_SHARE 0.64
#include "model/converter/converter.h"

static const converter_numbers NUMBERS = {
    .hertz = 2.5e6,
    .every = 1,
    .volts = 0.8,
    .gain = 120,
    .lag = 30e-6,
    /* The chip compares at every moment: in figure 9-32 the coil has the current of the load after 1 us. */
    .swift = 1,
    .henries = 2.2e-6,
    .most = 4.2,
    .most_after = 3.5,
    .shortest = 80e-9,
    .widest = 1,
    .good = {0.90, 0.95, 9, 9},
    .quiet = 17e-6,
    .off = 1.5e-6,
    .transition = 10e-9,
    .charge = 0.5e-9,
    .high = 0.085,
    .low = 0.035,
    .slow = 2.5e-6,
};
#define SLOW_HERTZ 1.25e6
#define MORE 1.05        /* with DEF high */
#define SHORT_VOLTS 0.5  /* at VOS; with less, */
#define SHORT_AMPS 1.6   /* the limit is this */
#define PULL_OHMS 400e3  /* at a pin that is low */
#define NO_PULL_OHMS 1e9 /* and at one that is high */

typedef struct chip {
    converter_state control;
    double hertz;
} chip;

static converter_numbers numbers(nh_part *p, chip *c) {
    converter_numbers k = NUMBERS;
    if (nh_level(p, PIN_FSW)) {
        k.hertz = SLOW_HERTZ;
        k.every = 1;
    }
    if (nh_level(p, PIN_DEF))
        k.volts *= MORE;
    if (nh_volts(p, PIN_VOS) < SHORT_VOLTS)
        k.most = k.most_after = SHORT_AMPS;
    if (k.hertz != c->hertz) {
        c->hertz = k.hertz;
        c->control.share = -1; /* the last period says nothing about the next */
        nh_tune(p, ELEM_STAGE_HERTZ, k.hertz);
    }
    return k;
}

static void pull(nh_part *p, int pin, int element) {
    nh_tune(p, element, nh_level(p, pin) ? NO_PULL_OHMS : PULL_OHMS);
}

/* The converter says that the output is not good; this chip says nothing while it is off. */
static void hush(nh_part *p, const chip *c) {
    if (c->control.phase == CONVERTER_OFF)
        nh_drive(p, PIN_PG, NH_Z);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    c->hertz = 0;
    converter_numbers k = numbers(p, c);
    converter_power(p, &k, &c->control, on);
    hush(p, c);
    pull(p, PIN_EN, ELEM_PULL_EN_OHMS);
    pull(p, PIN_DEF, ELEM_PULL_DEF_OHMS);
    pull(p, PIN_FSW, ELEM_PULL_FSW_OHMS);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    converter_numbers k = numbers(p, c);
    converter_wake(p, &k, &c->control);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_DEF)
        pull(p, pin, ELEM_PULL_DEF_OHMS);
    if (pin == PIN_FSW)
        pull(p, pin, ELEM_PULL_FSW_OHMS);
    if (pin == PIN_EN) {
        pull(p, pin, ELEM_PULL_EN_OHMS);
        converter_numbers k = numbers(p, c);
        converter_edge(p, &k, &c->control, pin, high);
        hush(p, c);
    }
}

const nh_model buck = {
    .name = "buck",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
