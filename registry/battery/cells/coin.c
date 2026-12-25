/* A lithium coin: it lies in a holder, and must not be charged. Turned round it touches both contacts of a holder with
 * its case, and gives nothing. */
#include "nh_model.h"

#define LEAST_OHMS 1e-3
#define HARMLESS_AMPS 10e-6    /* an estimate: what a diode lets back is less */
#define INTERVAL (100 * NH_MS) /* between two looks at the current */

typedef struct coin_state {
    bool said;
} coin_state;

static void place(nh_part *p) {
    nh_tune(p, ELEM_IN_CLOSED, nh_stimulus(p, STIM_CONNECTED) > 0.5 && nh_stimulus(p, STIM_TURNED) < 0.5);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(coin_state *)state = (coin_state){0};
    double ohms = nh_param(p, PARAM_CONTACTS);
    nh_tune(p, ELEM_ENDS_OHMS, ohms > LEAST_OHMS ? ohms : LEAST_OHMS);
    place(p);
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void wake(nh_part *p, void *state) {
    coin_state *s = state;
    /* From plus to minus inside: what goes into it. */
    double amps = nh_amps(p, ELEMENT_CELL);
    if (amps > HARMLESS_AMPS && !s->said) {
        nh_fault(p, "%.0f uA flow into a cell that cannot be charged: it swells and may burst", amps * 1e6);
        s->said = true;
    }
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    place(p);
}

const nh_model cr2032 = {
    .name = "cr2032",
    .state_size = sizeof(coin_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
