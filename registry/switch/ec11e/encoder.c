/* Alps Alpine EC11E18, 36 detents and 18 pulses in a turn, with a button below its shaft.
 *
 * A changes in the middle between two detents, B at the detent itself: there "it cannot be
 * specified", says the drawing of its waves, so this model lets chance decide each time.
 * Clockwise A is ahead of B. Somebody who turns the knob does it at a turn in a second,
 * at which the datasheet measures the chatter. */
#include "nh_model.h"

#include "model/contact/contact.h"

#define DETENT (NH_S / 36)

typedef struct encoder {
    contact a, b, button;
    int32_t at; /* the detent in which it is, or that it has left */
    int8_t way; /* 1: clockwise, -1, 0: at rest */
    uint8_t step;
    nh_time next;
} encoder;

/* Of the contact A in a detent; and of B between it and the next one clockwise. */
static bool closed_in(int32_t detent) {
    return detent & 1;
}

static int32_t wanted(nh_part *p) {
    double v = nh_stimulus(p, STIM_TURNED);
    v = v > -1e6 ? (v < 1e6 ? v : 1e6) : -1e6;
    return (int32_t)(v + (v < 0 ? -0.5 : 0.5));
}

static void plan(nh_part *p, const encoder *s) {
    nh_time next = s->next;
    next = s->a.next < next ? s->a.next : next;
    next = s->b.next < next ? s->b.next : next;
    next = s->button.next < next ? s->button.next : next;
    nh_wake_at(p, next);
}

static void leave(nh_part *p, encoder *s) {
    int32_t to = wanted(p);
    s->way = to > s->at ? 1 : to < s->at ? -1 : 0;
    s->step = 0;
    s->next = s->way ? nh_now(p) + DETENT / 10 : NH_NEVER;
}

static void turn(nh_part *p, encoder *s) {
    nh_time chatter = contact_time(p, STIM_CHATTER);
    int32_t below = s->way > 0 ? s->at : s->at - 1;
    switch (s->step++) {
    case 0:
        contact_move(p, &s->b, ELEM_B_CLOSED, closed_in(below), chatter);
        s->next = nh_now(p) + DETENT * 4 / 10;
        break;
    case 1:
        contact_move(p, &s->a, ELEM_A_CLOSED, closed_in(s->at + s->way), chatter);
        s->next = nh_now(p) + DETENT / 2;
        break;
    default:
        s->at += s->way;
        contact_move(p, &s->b, ELEM_B_CLOSED, contact_noise(&s->b) & 1, chatter);
        leave(p, s);
    }
}

static void power(nh_part *p, void *state, bool on) {
    encoder *s = state;
    if (!on)
        return;
    s->a.noise = 0x9e3779b9;
    s->b.noise = 0x7f4a7c15;
    s->button.noise = 0x2545f491;
    s->at = wanted(p);
    s->next = NH_NEVER;
    contact_put(p, &s->a, ELEM_A_CLOSED, closed_in(s->at));
    contact_put(p, &s->b, ELEM_B_CLOSED, contact_noise(&s->b) & 1);
    contact_put(p, &s->button, ELEM_BUTTON_CLOSED, nh_stimulus(p, STIM_PRESSED) >= 0.5);
    plan(p, s);
}

static void wake(nh_part *p, void *state) {
    encoder *s = state;
    contact_wake(p, &s->a, ELEM_A_CLOSED);
    contact_wake(p, &s->b, ELEM_B_CLOSED);
    contact_wake(p, &s->button, ELEM_BUTTON_CLOSED);
    if (s->next <= nh_now(p))
        turn(p, s);
    plan(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    encoder *s = state;
    if (index == STIM_PRESSED)
        contact_move(p, &s->button, ELEM_BUTTON_CLOSED, value >= 0.5, contact_time(p, STIM_BOUNCE));
    if (index == STIM_TURNED && s->way == 0)
        leave(p, s);
    plan(p, s);
}

const nh_model ec11e = {
    .name = "ec11e",
    .state_size = sizeof(encoder),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
