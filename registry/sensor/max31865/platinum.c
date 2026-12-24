/* A resistor of platinum after IEC 751, with the numbers in the datasheet of the MAX31865. */
#include "nh_model.h"

static void show(nh_part *p) {
    double t = nh_stimulus(p, STIM_CELSIUS);
    double r = 1 + 3.90830e-3 * t - 5.77500e-7 * t * t;
    if (t < 0)
        r -= 4.18301e-12 * (t - 100) * t * t * t;
    nh_tune(p, ELEM_WIRE_OHMS, nh_param(p, PARAM_ZERO) * r);
    nh_tune(p, ELEM_WHOLE_CLOSED, nh_stimulus(p, STIM_CONNECTED) >= 0.5);
}
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        show(p);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    (void)value;
    show(p);
}

const nh_model platinum = {.name = "platinum", .power = power, .stimulus = stimulus};
