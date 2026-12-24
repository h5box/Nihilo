/* A switch whose current limit is set by a resistor at ISET. A known current makes a voltage
 * across it, which says how large it is. */
#include "nh_model.h"

#define PROBE 10e-6   /* A, as the element `probe` has it */
#define FACTOR 6800.0 /* V */
#define LEAST_OHMS 3400.0
#define MOST_OHMS 17000.0
/* ISET needs a moment after the supply has come, and a turned knob has to be seen. */
#define SETTLE (20 * NH_US)

typedef struct limited {
    bool ready;
} limited;

static void follow(nh_part *p, const limited *s) {
    bool on = nh_level(p, PIN_EN);
    if (on && s->ready) {
        double ohms = nh_volts(p, PIN_ISET) / PROBE;
        if (ohms < 0.98 * LEAST_OHMS || ohms > 1.02 * MOST_OHMS)
            nh_fault(p, "%.0f ohm at ISET set no limit between 0.4 and 2 A", ohms);
        double amps = FACTOR / (ohms > LEAST_OHMS ? ohms : LEAST_OHMS) * nh_stimulus(p, STIM_SHARE);
        nh_tune(p, ELEM_PASS_LIMIT, amps);
        nh_tune(p, ELEM_PASS_SHORT, amps / 2);
    }
    nh_tune(p, ELEM_ON_VOLTS, on && s->ready ? 2 : 0);
    nh_tune(p, ELEM_DISCHARGE_CLOSED, !on);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    follow(p, state);
    nh_wake_at(p, nh_now(p) + SETTLE);
}

static void wake(nh_part *p, void *state) {
    limited *s = state;
    s->ready = true;
    follow(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    follow(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    follow(p, state);
}

const nh_model limited_switch = {
    .name = "limited_switch",
    .state_size = sizeof(limited),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
