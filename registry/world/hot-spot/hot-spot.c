/* A thermistor by its maker's table of resistances: Murata, catalogue R44E, page 14, NCPxxXH103. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

/* ln(R / R25) = B x + C x^2 with x = 1 / T - 1 / T25, through the table's 68.237 kohm at -20 C and
 * 1.452 kohm at 85 C. Between -20 and 125 C it is within 0.3 % of the table, at -40 C 2 % below it. */
#define OHMS 10000.0
#define B 3331.1
#define C (-1.8446e5)

static void warm(nh_part *p, double celsius) {
    double x = 1 / (celsius + 273.15) - 1 / 298.15;
    nh_tune(p, ELEM_R_OHMS, OHMS * nh_exp(x * (B + C * x)));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on) {
        warm(p, nh_stimulus(p, STIM_TEMPERATURE));
    }
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_TEMPERATURE) {
        warm(p, value);
    }
}

const nh_model hot_spot = {
    .power = power,
    .stimulus = stimulus,
};
