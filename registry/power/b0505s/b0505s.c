/* B0505S-1WR3: what a transformer between two rectifiers does, on the average. Numbers of the V1.0 pages. */
#include "nh_model.h"

#define LOOK (20 * NH_US)
/* 5 V behind 0.26 V of `most` and `winding` and 0.33 V of the rectifier. */
#define TURNS 1.118
#define IDLE_AMPS 6e-3
/* Of the input for each ampere of the output: 1 W from 1.163 W, less what flows without a load. */
#define RATIO 1.133

typedef struct chip {
    double volts, amps; /* as they were set */
} chip;

/* Every change is a new solution of the circuit: what is less than a thousandth waits. */
static void tune(nh_part *p, int param, double *was, double to) {
    double by = to > *was ? to - *was : *was - to;
    if (by == 0 || (to != 0 && by < 1e-3 * *was))
        return;
    *was = to;
    nh_tune(p, param, to);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on) {
        tune(p, ELEM_TURNS_VOLTS, &c->volts, 0);
        tune(p, ELEM_TAKE_AMPS, &c->amps, 0);
        nh_wake_at(p, NH_NEVER);
        return;
    }
    nh_wake_at(p, nh_now(p));
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    double in = nh_volts(p, PIN_VIN) - nh_volts(p, PIN_GND), out = nh_amps(p, ELEMENT_RECTIFIER);
    tune(p, ELEM_TURNS_VOLTS, &c->volts, TURNS * in);
    tune(p, ELEM_TAKE_AMPS, &c->amps, IDLE_AMPS + RATIO * (out > 0 ? out : 0));
    nh_wake_at(p, nh_now(p) + LOOK);
}

const nh_model b0505s = {
    .name = "b0505s",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
};
