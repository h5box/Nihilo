/* A thermistor whose resistance follows its temperature: ln(R / ohms) = beta x + bend x^2 + twist x^3 with
 * x = 1 / T - 1 / 298.15 K. With `beta` alone it is the B value of a document, the others come from its table. An
 * element `resistor r`, the stimuli `temperature` and `deviation`, the share by which the resistance of this piece is
 * off. */
#include "nh_math.h"
#include "nh_model.h"

static void warm(nh_part *p) {
    double x = 1 / (nh_stimulus(p, STIM_TEMPERATURE) + 273.15) - 1 / 298.15;
    double curve = x * (nh_param(p, PARAM_BETA) + x * (nh_param(p, PARAM_BEND) + x * nh_param(p, PARAM_TWIST)));
    nh_tune(p, ELEM_R_OHMS, nh_param(p, PARAM_OHMS) * (1 + nh_stimulus(p, STIM_DEVIATION)) * nh_exp(curve));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        warm(p);
    }
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    (void)value;
    warm(p);
}

const nh_model ntc_model = {
    .power = power,
    .stimulus = stimulus,
};
