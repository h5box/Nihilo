/* While its enable pin switches the regulator off, a resistor takes the charge from its output: the switch `discharge`
 * of the circuit. The model runs while there is a supply, so without one the output is left alone. */
#include "nh_model.h"

#if defined PIN_EN
#define ENABLE PIN_EN
#elif defined PIN_CE
#define ENABLE PIN_CE
#elif defined PIN_VEN
#define ENABLE PIN_VEN
#elif defined PIN_ON
#define ENABLE PIN_ON
#elif defined PIN_SHDN
#define ENABLE PIN_SHDN
#elif defined PIN_NSHDN
#define ENABLE PIN_NSHDN
#elif defined PIN_STBY
#define ENABLE PIN_STBY
#elif defined PIN_ON_OFF
#define ENABLE PIN_ON_OFF
#endif

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    nh_tune(p, ELEM_DISCHARGE_CLOSED, on && !nh_level(p, ENABLE));
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)pin, (void)high;
    nh_tune(p, ELEM_DISCHARGE_CLOSED, !nh_level(p, ENABLE));
}

const nh_model ldo_discharge = {.name = "ldo_discharge", .power = power, .edge = edge};
