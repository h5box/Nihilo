#include "nh_model.h"

typedef struct {
    double grams;
} state;

static void apply(nh_part *p, state *s) {
    double d = s->grams / 3000.0 * 1e-3;
    nh_tune(p, ELEM_R1_OHMS, 1000.0 * (1 - d));
    nh_tune(p, ELEM_R2_OHMS, 1000.0 * (1 + d));
    nh_tune(p, ELEM_R3_OHMS, 1000.0 * (1 + d));
    nh_tune(p, ELEM_R4_OHMS, 1000.0 * (1 - d));
}

static void power(nh_part *p, void *v, bool on) {
    state *s = v;
    if (!on)
        return;
    s->grams = nh_stimulus(p, STIM_GRAMS);
    apply(p, s);
}

static void stimulus(nh_part *p, void *v, int index, double value) {
    state *s = v;
    if (index == STIM_GRAMS)
        s->grams = value;
    apply(p, s);
}

const nh_model bar = {.name = "bar", .state_size = sizeof(state), .power = power, .stimulus = stimulus};
