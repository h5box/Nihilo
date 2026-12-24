/* While EN switches the regulator off, 60 ohm take the charge from its output.
 * That needs a supply: without one, or with EN tied to it, the output is left
 * alone. */
#include "nh_model.h"

#define LEAST_VOLTS 2.5
/* How soon it is seen that the supply has gone or come back meanwhile. */
#define INTERVAL (10 * NH_MS)

typedef struct discharge {
    bool closed;
} discharge;

static void decide(nh_part *p, discharge *s) {
    bool off = !nh_level(p, PIN_EN);
    bool closed = off && nh_volts(p, PIN_VIN) >= LEAST_VOLTS;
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

const nh_model ap2112k = {
    .name = "ap2112k",
    .state_size = sizeof(discharge),
    .power = power,
    .wake = wake,
    .edge = edge,
};
