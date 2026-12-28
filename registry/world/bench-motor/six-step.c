#include "nh_model.h"

/* Nothing conducts for as long after a change: else both switches of a wire would for a moment. */
#define BETWEEN (1 * NH_US)

typedef struct {
    int way;
} steps;

static void set(nh_part *p, int way) {
    /* U to V, U to W, V to W, V to U, W to U, W to V */
    static const int FROM[] = {-1, 0, 0, 1, 1, 2, 2}, TO[] = {-1, 1, 2, 2, 0, 0, 1};
    static const int UP[] = {ELEM_UP_U_CLOSED, ELEM_UP_V_CLOSED, ELEM_UP_W_CLOSED};
    static const int DOWN[] = {ELEM_DOWN_U_CLOSED, ELEM_DOWN_V_CLOSED, ELEM_DOWN_W_CLOSED};
    for (int i = 0; i < 3; i++) {
        nh_tune(p, UP[i], FROM[way] == i);
        nh_tune(p, DOWN[i], TO[way] == i);
    }
}

static void look(nh_part *p, steps *s) {
    static const int WAYS[] = {PARAM_S1, PARAM_S2, PARAM_S3, PARAM_S4, PARAM_S5, PARAM_S6};
    int said = nh_level(p, PIN_H1) + 2 * nh_level(p, PIN_H2) + 4 * nh_level(p, PIN_H3);
    int way = nh_stimulus(p, STIM_ON) > 0 && said > 0 && said < 7 ? (int)(nh_param(p, WAYS[said - 1]) + 0.5) : 0;
    if (way == s->way)
        return;
    s->way = way;
    set(p, 0);
    nh_wake_at(p, nh_now(p) + BETWEEN);
}

static void wake(nh_part *p, void *state) {
    set(p, ((steps *)state)->way);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    look(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    look(p, state);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        look(p, state);
}

const nh_model six_step = {
    .name = "six_step", .state_size = sizeof(steps), .power = power, .wake = wake, .edge = edge, .stimulus = stimulus};
