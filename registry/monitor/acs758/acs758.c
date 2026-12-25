/* ACS758: its sensitivity goes with the supply. The rest of it is circuit elements. */
#include "nh_model.h"

#define LOOK (200 * NH_US)
#define GAIN (20e-3 / 0.1e-3) /* 20 mV/A over 0.1 mohm */

typedef struct chip {
    double gain;
} chip;

static void follow(nh_part *p, chip *c) {
    double gain = GAIN * nh_volts(p, PIN_VCC) / 5 * nh_stimulus(p, STIM_STRENGTH);
    double change = gain > c->gain ? gain - c->gain : c->gain - gain;
    if (change < 5e-4 * GAIN)
        return;
    c->gain = gain;
    nh_tune(p, ELEM_HALL_GAIN, gain);
    nh_tune(p, ELEM_HALL_VOS, nh_stimulus(p, STIM_OFFSET) / gain);
}

static void wake(nh_part *p, void *state) {
    follow(p, state);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    ((chip *)state)->gain = 0;
    if (on)
        wake(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    ((chip *)state)->gain = 0;
    follow(p, state);
}

const nh_model acs758 = {
    .name = "acs758",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
