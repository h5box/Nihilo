/* R = 10 kohm x exp(3435 K x (1/T - 1/298.15 K)): the usual two-point formula, with B between 25 and 85 C. */
#include "nh_model.h"

#include <math.h>

static void settle(nh_part *p) {
    double kelvin = nh_stimulus(p, STIM_TEMPERATURE) + 273.15;
    double b = 3435 * nh_stimulus(p, STIM_SLOPE);
    nh_tune(p, ELEM_BEAD_OHMS, 10e3 * nh_stimulus(p, STIM_GRADE) * exp(b * (1 / kelvin - 1 / 298.15)));
}

static void power(nh_part *p, void *st, bool on) {
    (void)st;
    if (on)
        settle(p);
}

static void stimulus(nh_part *p, void *st, int index, double value) {
    (void)st;
    (void)index;
    (void)value;
    settle(p);
}

const nh_model probe = {.name = "probe", .state_size = 1, .power = power, .stimulus = stimulus};
