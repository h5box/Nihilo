/* The threshold differs from piece to piece, from 0.65 V to 1.45 V. The transistor
 * in the circuit is one with a high threshold, so a gate that rests in between
 * looks safely off here, while others of its type conduct. */
#include "nh_model.h"

#define LEAST_THRESHOLD 0.65
#define MOST_THRESHOLD 1.45
/* An edge, however slow, is no rest. */
#define INTERVAL (10 * NH_MS)
#define RESTS 2
#define SAME_VOLTS 0.02

typedef struct gate {
    double volts;
    uint8_t rests; /* intervals in which it has stayed there */
} gate;

static double drive(nh_part *p) {
    return nh_volts(p, PIN_G) - nh_volts(p, PIN_S);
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
    if (g->rests == RESTS) {
        nh_fault(p,
                 "the gate rests at %.2f V: the threshold is anywhere from %.2f V to %.2f V, so one piece is on there "
                 "and another off",
                 volts, LEAST_THRESHOLD, MOST_THRESHOLD);
    }
    nh_wake_at(p, nh_now(p) + INTERVAL);
}

const nh_model ao3400a = {
    .name = "ao3400a",
    .state_size = sizeof(gate),
    .power = power,
    .wake = wake,
};
