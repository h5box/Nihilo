/* Balancer HY2213: a comparator with a delay before it calls a cell full. */
#include "nh_model.h"

#define FULL 4.200
#define FULL_SPREAD 0.025
#define FULL_OVER 4.190
#define FULL_OVER_SPREAD 0.035
#define EMPTY 2.7 /* V: below, it rests */
#define RUN_AMPS 2e-6
#define REST_AMPS 0.5e-6 /* the most that the document allows, it has no typical value */
#define STEP NH_MS
#define FULL_LATE 250 /* steps */

typedef struct balancer {
    bool full, rests;
    uint16_t full_for;
} balancer;

static void show(nh_part *p, const balancer *b) {
    nh_tune(p, ELEM_UP_CLOSED, b->full);
    nh_tune(p, ELEM_DOWN_CLOSED, !b->full);
    nh_tune(p, ELEM_SELF_AMPS, b->rests ? REST_AMPS : RUN_AMPS);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(balancer *)state = (balancer){0};
    show(p, state);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void wake(nh_part *p, void *state) {
    balancer *b = state, before = *b;
    double cell = nh_volts(p, PIN_VDD) - nh_volts(p, PIN_VSS), more = nh_stimulus(p, STIM_DEVIATION);
    double over = FULL_OVER + FULL_OVER_SPREAD * more;
    if (cell <= FULL + FULL_SPREAD * more)
        b->full_for = 0;
    else if (b->full_for < FULL_LATE)
        b->full_for++;
    if (b->full_for >= FULL_LATE)
        b->full = true;
    else if (cell < over)
        b->full = false;
    b->rests = cell < EMPTY;
    if (b->full != before.full || b->rests != before.rests)
        show(p, b);
    nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model hy2213 = {
    .name = "hy2213",
    .state_size = sizeof(balancer),
    .power = power,
    .wake = wake,
};
