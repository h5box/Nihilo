/* The threshold differs from piece to piece, from 0.5 V to 1.3 V. The transistor
 * in the circuit is one with a high threshold, so a gate that rests in between
 * looks safely off here, while others of its type conduct.
 *
 * Neither voltage nor current between drain and source: it is in a line of a signal, held at one level from
 * both sides, and nothing depends on whether it conducts. */
#include <math.h>

#include "nh_model.h"

#define LEAST_THRESHOLD 0.5
#define MOST_THRESHOLD 1.3
/* An edge, however slow, is no rest. */
#define INTERVAL (10 * NH_MS)
#define RESTS 2
#define SAME_VOLTS 0.02
/* What a transistor with a load shows: voltage while it is closed, current while it conducts. */
#define LOAD_VOLTS 0.3
#define LOAD_AMPS 50e-6
/* Datasheet, page 1: between gate and source, either way. */
#define HIGHEST_VOLTS 12

typedef struct gate {
    double volts;
    uint8_t rests; /* intervals in which it has stayed there */
} gate;

static double drive(nh_part *p) {
    return nh_volts(p, PIN_S) - nh_volts(p, PIN_G);
}

static bool loaded(nh_part *p) {
    double volts = nh_volts(p, PIN_D) - nh_volts(p, PIN_S);
    return fabs(volts) > LOAD_VOLTS || fabs(nh_amps(p, ELEMENT_M)) > LOAD_AMPS;
}

static void power(nh_part *p, void *state, bool on) {
    gate *g = state;
    if (!on)
        return;
    g->volts = drive(p);
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

static void wake(nh_part *p, void *state) {
    gate *g = state;
    double volts = drive(p), change = volts - g->volts;
    bool between = volts > LEAST_THRESHOLD && volts < MOST_THRESHOLD;
    bool same = change < SAME_VOLTS && change > -SAME_VOLTS;
    g->volts = volts;
    g->rests = !between || !same ? 0 : g->rests < RESTS ? g->rests + 1 : RESTS;
    if (volts > HIGHEST_VOLTS || volts < -HIGHEST_VOLTS)
        nh_fault(p, "%.1f V between gate and source: more than %d V break the oxide", -volts, HIGHEST_VOLTS);
    if (g->rests == RESTS && loaded(p)) {
        nh_fault(p,
                 "the gate rests at -%.2f V: the threshold is anywhere from -%.2f V to -%.2f V, so one piece is on "
                 "there and another off",
                 volts, LEAST_THRESHOLD, MOST_THRESHOLD);
    }
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

const nh_model ao3401a = {
    .name = "ao3401a",
    .state_size = sizeof(gate),
    .power = power,
    .wake = wake,
};
