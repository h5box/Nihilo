/* A clock whose numbers stand in the package. It is there `starts` after its supply, and after its enable if it has
 * one: the documents name that time for the supply, and for the enable it is taken to be the same.
 *
 * Pins: VCC, OUT and perhaps OE. Parameters: `hertz` and `duty`; `quiet`, what it takes while it runs, and `idle`,
 * while OE holds it; `enable`, 1 for an OE that lets it run while it is high. The stimulus `off` is how far its
 * frequency is off, ppm.
 *
 * Those who can hear a frequency are told it, for others every edge is on the wire, and in `--exact` for all. Left out:
 * its jitter, and that it takes longer to be exact than to run. */
#include "nh_model.h"

typedef struct oscillator {
    bool runs;
} oscillator;

static bool enabled(nh_part *p) {
#ifdef PIN_OE
    return nh_level(p, PIN_OE) == (nh_param(p, PARAM_ENABLE) > 0.5);
#else
    (void)p;
    return true;
#endif
}

static void begin(nh_part *p, oscillator *s) {
    bool on = enabled(p);
    s->runs = false;
    nh_drive(p, PIN_OUT, NH_Z);
    nh_load(p, PIN_VCC, nh_param(p, on ? PARAM_QUIET : PARAM_IDLE));
    nh_wake_at(p, on ? nh_now(p) + (nh_time)(nh_param(p, PARAM_STARTS) * 1e12 + 0.5) : NH_NEVER);
}

static void sound(nh_part *p) {
    nh_pwm(p, PIN_OUT, nh_param(p, PARAM_HERTZ) * (1 + 1e-6 * nh_stimulus(p, STIM_OFF)), nh_param(p, PARAM_DUTY));
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        begin(p, state);
}

static void wake(nh_part *p, void *state) {
    oscillator *s = state;
    if (s->runs || !enabled(p))
        return;
    s->runs = true;
    sound(p);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    begin(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    if (((const oscillator *)state)->runs)
        sound(p);
}

const nh_model oscillator_model = {
    .name = "oscillator",
    .state_size = sizeof(oscillator),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
