/* TPS63020: 2.4 MHz, average current mode, four switches. Typical values of SLVS916C. */
#include "model/buckboost/buckboost.h"

static const buckboost_numbers NUMBERS = {
    .hertz = 2.4e6,
    .volts = 0.5,
    .rest_low = 0.5125,
    .rest_high = 0.5175,
    .burst = 0.25,
    .small = 0.1,
    .back = 0.5,
    .gain = 90,
    .lag = 20e-6,
    .henries = 1.5e-6,
    .most_down = 4,
    .most_up = 3.2,
    .clear = 1.35,
    .short_amps = 0.4,
    .short_from = 1.2,
    .weak_amps = 1.2,
    .weak_low = 1.8,
    .weak_from = 2.3,
    .rise = 18e3,
    .too_much = 6.2,
    .quiet_in = 25e-6,
    .quiet_out = 5e-6,
    .off = 0.1e-6,
    .gates = 0.6e-9,
    .transition_down = 8.5e-9,
    .transition_up = 17e-9,
};

typedef struct chip {
    buckboost_state control;
    bool bad;
} chip;

/* It lets go while the part is off: nothing is said of that. */
static void tell(nh_part *p, chip *c) {
    if (c->control.limited == c->bad)
        return;
    c->bad = c->control.limited;
    nh_drive(p, PIN_PG, c->bad ? NH_LOW : NH_HIGH);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    nh_drive(p, PIN_PG, NH_HIGH);
    buckboost_power(p, &NUMBERS, &c->control, on, nh_level(p, PIN_EN));
    tell(p, c);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    buckboost_wake(p, &NUMBERS, &c->control, !nh_level(p, PIN_PS_SYNC));
    tell(p, c);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_EN)
        buckboost_enable(p, &NUMBERS, &c->control, high);
    tell(p, c);
}

const nh_model buckboost = {
    .name = "buckboost",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
