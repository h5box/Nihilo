#include "nh_model.h"

typedef struct gate {
    bool high;
} gate;

static void wake(nh_part *p, void *state) {
    gate *s = state;
    double hertz = nh_stimulus(p, STIM_HERTZ);
    s->high = hertz > 0 && !s->high;
    nh_drive(p, PIN_OUT, s->high ? NH_HIGH : NH_LOW);
    if (hertz > 0)
        nh_wake_at(p, nh_now(p) + (nh_time)(0.5 / hertz * (double)NH_S));
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    wake(p, state);
}

const nh_model square = {
    .name = "square",
    .state_size = sizeof(gate),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
