/* A slide switch that joins its middle contact with one of the two outer ones. The drawing
 * says neither how long the contacts bounce nor that one opens before the other closes; the
 * times are estimates, see package.nhl. */
#include "nh_model.h"

#include "model/contact/contact.h"

typedef struct slide {
    contact one, three;
    bool to_one;   /* where the finger has pushed it */
    nh_time lands; /* there, or NH_NEVER */
} slide;

static void plan(nh_part *p, const slide *s) {
    nh_time next = s->lands;
    next = s->one.next < next ? s->one.next : next;
    next = s->three.next < next ? s->three.next : next;
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    slide *s = state;
    if (!on)
        return;
    s->one.noise = 0x9e3779b9;
    s->three.noise = 0x7f4a7c15;
    s->to_one = nh_stimulus(p, STIM_POSITION) >= 0.5;
    s->lands = NH_NEVER;
    contact_put(p, &s->one, ELEM_ONE_CLOSED, s->to_one);
    contact_put(p, &s->three, ELEM_THREE_CLOSED, !s->to_one);
    plan(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    slide *s = state;
    bool to_one = value >= 0.5;
    if (index != STIM_POSITION || to_one == s->to_one)
        return;
    s->to_one = to_one;
    contact_put(p, &s->one, ELEM_ONE_CLOSED, false);
    contact_put(p, &s->three, ELEM_THREE_CLOSED, false);
    s->lands = nh_now(p) + contact_time(p, STIM_TRAVEL);
    plan(p, s);
}

static void wake(nh_part *p, void *state) {
    slide *s = state;
    contact_wake(p, &s->one, ELEM_ONE_CLOSED);
    contact_wake(p, &s->three, ELEM_THREE_CLOSED);
    if (s->lands <= nh_now(p)) {
        s->lands = NH_NEVER;
        nh_time bounce = contact_time(p, STIM_BOUNCE);
        if (s->to_one)
            contact_move(p, &s->one, ELEM_ONE_CLOSED, true, bounce);
        else
            contact_move(p, &s->three, ELEM_THREE_CLOSED, true, bounce);
    }
    plan(p, s);
}

const nh_model slide_switch = {
    .name = "slide_switch",
    .state_size = sizeof(slide),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
