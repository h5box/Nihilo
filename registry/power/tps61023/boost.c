/* TPS61023: 1 MHz, valley current mode, cuts the output off. Typical values of SLVSF14B. */
#include "model/boost/boost.h"

static const boost_numbers NUMBERS = {
    .hertz = 1e6,
    .volts = 0.595,
    .rest = 0.601,
    .pulses = 3,
    .through = 1.01,
    .again = 0.97,
    .too_much = 5.7,
    .enough = 5.6,
    .gain = 73,
    .lag = 15e-6,
    .henries = 1e-6,
    .most = 3.7,
    .shortest = 96e-9,
    .least_off = 80e-9,
    .charge_low = 0.35,
    .charge_from = 0.4,
    .charge_more = 0.52,
    .weak = 1.8,
    .rise = 0.3e-3,
    .quiet_in = 0.9e-6,
    .quiet_out = 20e-6,
    .off = 0.1e-6,
    .transition = 10e-9,
    .charge = 3e-9,
};

typedef struct chip {
    boost_state control;
    double hertz;
} chip;

static boost_numbers numbers(const chip *c) {
    boost_numbers k = NUMBERS;
    k.hertz = c->hertz;
    return k;
}

/* Section 7.3.3: 1 MHz from 1.5 V on, half of it below 1 V. In steps, for each costs a new solution of the circuit. */
static void time_pulses(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VIN), wanted = in >= 1.45 ? 1e6 : in >= 1.25 ? 0.8e6 : in >= 1.05 ? 0.6e6 : 0.5e6;
    if (wanted == c->hertz)
        return;
    c->hertz = wanted;
    nh_tune(p, ELEM_STAGE_HERTZ, wanted);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on)
        c->hertz = NUMBERS.hertz;
    boost_numbers k = numbers(c);
    boost_power(p, &k, &c->control, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    time_pulses(p, c);
    boost_numbers k = numbers(c);
    boost_wake(p, &k, &c->control);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    boost_numbers k = numbers(c);
    boost_edge(p, &k, &c->control, pin, high);
}

const nh_model boost = {
    .name = "boost",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
