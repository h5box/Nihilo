/* A module that carries power across an isolation, on the average over its periods. Elements: `supply turns` behind the
 * isolation, `load take` at the input, `diode rectifier` into the output, and `resistor sees` with `resistor rests`
 * from one end of the input to the other, for whatever its pins are called. Params:
 *
 *   nominal     volts at the input for which the numbers hold
 *   gives       volts of `turns` at that input
 *   regulated   1: these volts stay whatever the input has, and the current of the input goes against its voltage;
 *               0: they follow the input, by `follows` times its change
 *   idle        amperes of the input without a load
 *   ratio       further amperes of the input for each of the output */
#include "nh_model.h"
#include <math.h>

#define LOOK (20 * NH_US)
/* Of `sees` and `rests` together. */
#define SEES_OHMS 1e6

typedef struct module {
    double volts, amps; /* as they were set */
} module;

/* Every change is a new solution of the circuit: what is less than a thousandth waits. */
static void tune(nh_part *p, int param, double *was, double to) {
    if (to == *was || (to != 0 && fabs(to - *was) < 1e-3 * *was))
        return;
    *was = to;
    nh_tune(p, param, to);
}

static void power(nh_part *p, void *state, bool on) {
    module *s = state;
    if (!on) {
        tune(p, ELEM_TURNS_VOLTS, &s->volts, 0);
        tune(p, ELEM_TAKE_AMPS, &s->amps, 0);
    }
    nh_wake_at(p, on ? nh_now(p) : NH_NEVER);
}

static void wake(nh_part *p, void *state) {
    module *s = state;
    double in = nh_amps(p, ELEMENT_SEES) * SEES_OHMS, out = fmax(nh_amps(p, ELEMENT_RECTIFIER), 0.0);
    double share = in / nh_param(p, PARAM_NOMINAL), gives = nh_param(p, PARAM_GIVES);
    bool regulated = nh_param(p, PARAM_REGULATED) > 0;
    double takes = nh_param(p, PARAM_RATIO) * out / (regulated ? fmax(share, 0.1) : 1);
    tune(p, ELEM_TURNS_VOLTS, &s->volts,
         regulated ? gives : fmax(gives * (1 + nh_param(p, PARAM_FOLLOWS) * (share - 1)), 0.0));
    tune(p, ELEM_TAKE_AMPS, &s->amps, nh_param(p, PARAM_IDLE) + takes);
    nh_wake_at(p, nh_now(p) + LOOK);
}

const nh_model isolated_converter_model = {
    .name = "isolated-converter",
    .state_size = sizeof(module),
    .power = power,
    .wake = wake,
};
