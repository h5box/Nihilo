/* The module as its supplies see it: 3.3 V when there are 5 V and PMIC_Enable is high, 1.8 V at
 * least 1 ms later, and off again in one step. No software runs here. */
#include "nh_model.h"

/* "typically around 1.3 mA" with PMIC_Enable low. */
#define ASLEEP_AMPS 1.3e-3
#define SECOND_RAIL (1 * NH_MS)

typedef struct module {
    bool runs;
} module;

static void rails(nh_part *p, bool v3v3, bool v1v8) {
    nh_tune(p, ELEM_START_3V3_CLOSED, v3v3);
    nh_tune(p, ELEM_EMPTY_3V3_CLOSED, !v3v3);
    nh_tune(p, ELEM_START_1V8_CLOSED, v1v8);
    nh_tune(p, ELEM_EMPTY_1V8_CLOSED, !v1v8);
}

static void draw(nh_part *p, const module *s) {
    nh_tune(p, ELEM_SELF_AMPS, s->runs ? nh_stimulus(p, STIM_AMPS) : ASLEEP_AMPS);
}

static void decide(nh_part *p, module *s) {
    bool runs = nh_level(p, PIN_PMIC_ENABLE);
    if (runs == s->runs)
        return;
    s->runs = runs;
    rails(p, runs, false);
    draw(p, s);
    nh_wake_at(p, runs ? nh_now(p) + SECOND_RAIL : NH_NEVER);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on) {
        rails(p, false, false);
        nh_tune(p, ELEM_SELF_AMPS, 0);
        return;
    }
    draw(p, state);
    decide(p, state);
}

static void wake(nh_part *p, void *state) {
    const module *s = state;
    rails(p, s->runs, s->runs);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == PIN_PMIC_ENABLE)
        decide(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    draw(p, state);
}

const nh_model cm5 = {
    .name = "cm5",
    .state_size = sizeof(module),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
