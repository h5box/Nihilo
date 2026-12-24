/* While EN switches the regulator off, a resistor takes the charge from its output. That needs a
 * supply. For regulators whose pins are called IN and EN and whose switch is called `discharge`. */
#include "nh_model.h"

/* Below this the regulator is under its own lockout and does nothing on purpose. */
#define LEAST_VOLTS 1.3
/* How soon it is seen that the supply has gone or come back meanwhile. */
#define INTERVAL (10 * NH_MS)

typedef struct discharge {
    bool closed;
} discharge;

static void decide(nh_part *p, discharge *s) {
    bool off = !nh_level(p, PIN_EN);
    bool closed = off && nh_volts(p, PIN_IN) >= LEAST_VOLTS;
    if (closed != s->closed) {
        s->closed = closed;
        nh_tune(p, ELEM_DISCHARGE_CLOSED, closed);
    }
    nh_wake_at(p, off ? nh_now(p) + INTERVAL : NH_NEVER);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        decide(p, state);
}

static void wake(nh_part *p, void *state) {
    decide(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    decide(p, state);
}

const nh_model ldo_discharge = {
    .name = "ldo_discharge",
    .state_size = sizeof(discharge),
    .power = power,
    .wake = wake,
    .edge = edge,
};
