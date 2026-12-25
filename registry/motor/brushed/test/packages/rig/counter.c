#include "nh_model.h"

typedef struct counter {
    int at, edges;
} counter;

static void edge(nh_part *p, void *state, int pin, bool high) {
    counter *c = state;
    (void)pin, (void)high;
    bool a = nh_level(p, PIN_A), b = nh_level(p, PIN_B);
    int at = b ? (a ? 2 : 3) : a, step = (at - c->at) & 3;
    c->edges += step == 1 ? 1 : step == 3 ? -1 : 0;
    c->at = at;
    nh_tune(p, ELEM_TURNS_VOLTS, c->edges / 3200.0);
}

static void power(nh_part *p, void *state, bool on) {
    (void)p, (void)state, (void)on;
}

const nh_model counter_model = {.name = "counter", .state_size = sizeof(counter), .power = power, .edge = edge};
