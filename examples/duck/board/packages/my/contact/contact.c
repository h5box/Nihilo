/* A contact that changes at once and then opens and closes every 700 us for as long as it bounces. */
#include "nh_model.h"

typedef struct {
    nh_time until;
    bool closed, now;
} contact_state;

static void step(nh_part *p, contact_state *s) {
    bool last = nh_now(p) >= s->until;
    s->now = last ? s->closed : !s->now;
    nh_tune(p, ELEM_CONTACT_CLOSED, s->now);
    nh_wake_at(p, last ? NH_NEVER : nh_now(p) + 700 * NH_US);
}
static void power(nh_part *p, void *state, bool on) {
    contact_state *s = state;
    if (!on)
        return;
    s->closed = s->now = nh_stimulus(p, STIM_PRESSED) > 0.5;
    nh_tune(p, ELEM_CONTACT_CLOSED, s->now);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    contact_state *s = state;
    if (index != STIM_PRESSED || (value > 0.5) == s->closed)
        return;
    s->closed = value > 0.5;
    s->until = nh_now(p) + (nh_time)(nh_stimulus(p, STIM_BOUNCE) * (double)NH_S);
    step(p, s);
}
static void wake(nh_part *p, void *state) {
    step(p, state);
}

const nh_model contact = {
    .name = "contact", .state_size = sizeof(contact_state), .power = power, .stimulus = stimulus, .wake = wake};
