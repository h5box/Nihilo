/* Moves towards `to`, one edge at a time; forward, A leads B. */
#include "nh_model.h"

typedef struct quadrature {
    int at;
} quadrature_state;

static void wake(nh_part *p, void *state) {
    quadrature_state *q = state;
    int to = (int)nh_stimulus(p, STIM_TO);
    q->at += (to > q->at) - (to < q->at);
    int phase = q->at & 3;
    nh_drive(p, PIN_A, phase == 1 || phase == 2 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_B, phase >= 2 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_N, nh_stimulus(p, STIM_INDEX) > 0.5 ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + 10 * NH_US);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model quadrature = {
    .name = "quadrature", .state_size = sizeof(quadrature_state), .power = power, .wake = wake};
