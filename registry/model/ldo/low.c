/* A switch or a regulator whose enable pin the circuit cannot judge: it is on while the pin is low, or with
 * PARAM_ON_LEVEL while it is high against shares of a supply. `go` of the circuit is its enable. With a switch
 * `discharge` a resistor takes the charge from its output while it is off. */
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

#ifdef PARAM_ON_LEVEL
#define ON_LEVEL (nh_param(p, PARAM_ON_LEVEL) > 0)
#else
#define ON_LEVEL false
#endif

static void look(nh_part *p, bool on) {
    bool asked = nh_level(p, ENABLE) == ON_LEVEL;
    nh_tune(p, ELEM_GO_VOLTS, on && asked ? 1 : 0);
#ifdef ELEM_DISCHARGE_CLOSED
    nh_tune(p, ELEM_DISCHARGE_CLOSED, on && !asked);
#endif
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    look(p, on);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)pin, (void)high;
    look(p, true);
}

const nh_model ldo_low = {.name = "ldo_low", .power = power, .edge = edge};
