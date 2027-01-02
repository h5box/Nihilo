/* What the probes tell, see probe.c. */
#include "nh_model.h"

/* 4 V, from which on the chip charges, behind the divider at the gate. And a twentieth of the full current. */
#define DIVIDED (4.0 * 100 / 147)
#define CHARGES 0.05

typedef struct {
    double told;
} told;

static double at(nh_part *p, int pin) {
    return nh_on_shaft(p, pin).inertia - 1;
}

static void look(nh_part *p, told *t) {
    const double volts = at(p, PIN_GATE) >= DIVIDED || at(p, PIN_PROG) >= CHARGES ? at(p, PIN_SLEEP) : 0;
    if (volts != t->told) {
        t->told = volts;
        nh_tune(p, ELEM_TOLD_VOLTS, volts);
    }
    nh_wake_at(p, nh_now(p) + 2 * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        look(p, state);
}
static void wake(nh_part *p, void *state) {
    look(p, state);
}

const nh_model watch_model = {.name = "watch", .state_size = sizeof(told), .power = power, .wake = wake};
