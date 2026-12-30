/* How far apart the pulses of several lines are. */
#include "nh_model.h"

enum { LINES = 4 };
static const int PINS[LINES] = {PIN_A, PIN_B, PIN_C, PIN_D};

typedef struct {
    nh_time first, last;
    unsigned seen;
    double most;
} apart_state;

static void power(nh_part *p, void *state, bool on) {
    (void)p, (void)state, (void)on;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    apart_state *s = state;
    if (!high)
        return;
    for (int i = 0; i < LINES; i++)
        if (PINS[i] == pin) {
            if (!s->seen) {
                s->first = nh_now(p);
                nh_wake_at(p, s->first + (nh_time)(nh_param(p, PARAM_WINDOW) * (double)NH_S));
            }
            s->last = nh_now(p);
            s->seen |= 1u << i;
        }
}

static void wake(nh_part *p, void *state) {
    apart_state *s = state;
    const double us = (double)(s->last - s->first) / (double)NH_US;
    s->most = us > s->most ? us : s->most;
    nh_tune(p, ELEM_MOST_VOLTS, s->most / 10);
    nh_tune(p, ELEM_LINES_VOLTS, __builtin_popcount(s->seen));
    s->seen = 0;
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    apart_state *s = state;
    (void)index, (void)value;
    s->most = 0;
    nh_tune(p, ELEM_MOST_VOLTS, 0);
    nh_tune(p, ELEM_LINES_VOLTS, 0);
}

const nh_model apart = {
    .name = "apart",
    .state_size = sizeof(apart_state),
    .power = power,
    .edge = edge,
    .wake = wake,
    .stimulus = stimulus,
};
