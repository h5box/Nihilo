/* TPS63802: peak current mode, four switches, bursts. Typical values of SLVSEU9D. */
#include "model/buckboost/buckboost.h"

static const buckboost_numbers NUMBERS = {
    .hertz = 1.8e6,
    .volts = 0.5,
    .rest_low = 0.502,
    .rest_high = 0.508,
    .burst = 0.6,
    .small = 0.15,
    .back = 0.5, /* 0.9 A at the peak */
    .gain = 100,
    .lag = 20e-6,
    .henries = 0.47e-6,
    .most_down = 3.2,
    .most_up = 3.9,
    .clear = 1.3,
    .short_amps = 0.3,
    .short_from = 0.01,
    .weak_amps = 1.7,
    .weak_low = 1.3,
    .weak_from = 2.5,
    .rise = 17e3,
    .too_much = 5.7,
    .quiet_in = 11e-6,
    .quiet_out = 1e-6,
    .off = 45e-9,
    .gates = 0.7e-9,
    .transition_down = 11e-9,
    .transition_up = 13e-9,
};
#define START_DELAY (321 * NH_US)
#define TOO_MUCH_VOLTS 5.7 /* at VIN or VOUT */
#define GOOD 0.95
#define BAD 0.90

typedef struct chip {
    buckboost_state control;
    bool waits, good, back;
    nh_time begin;
} chip;

static void tell(nh_part *p, chip *c) {
    double share = nh_volts(p, PIN_FB) / NUMBERS.volts;
    c->good = c->control.phase != BUCKBOOST_OFF && share > (c->good ? BAD : GOOD) && !c->back &&
              nh_volts(p, PIN_VOUT) < TOO_MUCH_VOLTS;
    nh_drive(p, PIN_PG, c->good ? NH_Z : NH_LOW);
}

static void begin(nh_part *p, chip *c, bool enabled) {
    c->waits = enabled;
    if (enabled) {
        c->begin = nh_now(p) + START_DELAY;
        nh_wake_at(p, c->begin);
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    *c = (chip){0};
    buckboost_power(p, &NUMBERS, &c->control, true, false);
    begin(p, c, nh_level(p, PIN_EN));
    tell(p, c);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->waits && nh_now(p) >= c->begin) {
        c->waits = false;
        buckboost_enable(p, &NUMBERS, &c->control, true);
    } else {
        /* It would lift its own input. */
        c->back = nh_volts(p, PIN_VIN) > TOO_MUCH_VOLTS;
        buckboost_wake(p, &NUMBERS, &c->control, c->back || !nh_level(p, PIN_MODE));
    }
    tell(p, c);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_EN)
        return;
    if (!high)
        buckboost_enable(p, &NUMBERS, &c->control, false);
    begin(p, c, high);
    tell(p, c);
}

const nh_model buckboost = {
    .name = "buckboost",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
