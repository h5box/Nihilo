/* 103AT-2 by its maker's table: 27.28 kohm at 0 C, 17.96 at 10, 12.09 at 20, 8.313 at 30, 5.827 at 40, 4.160 at
 * 50, 3.020 at 60. */
#include "nh_math.h"
#include "nh_model.h"

/* ln(R / R25) = B x + C x^2 with x = 1 / T - 1 / T25, through the table's 67.77 kohm at -20 C and 1.451 kohm at 85 C.
 * Between -40 and 110 C it is within 0.3 % of the table. */
#define B 3325.8
#define C (-1.9509e5)

static void warm(nh_part *p) {
    double x = 1 / (nh_stimulus(p, STIM_TEMPERATURE) + 273.15) - 1 / 298.15;
    nh_tune(p, ELEM_R_OHMS, nh_param(p, PARAM_OHMS) * nh_exp(x * (B + C * x)));
    nh_tune(p, ELEM_JOINT_CLOSED, nh_stimulus(p, STIM_CONNECTED) >= 0.5);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        warm(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    warm(p);
}

const nh_model at103 = {
    .name = "at103",
    .power = power,
    .stimulus = stimulus,
};
