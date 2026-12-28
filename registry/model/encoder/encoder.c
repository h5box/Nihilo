/* An encoder with as many pulses as detents, and a button below its shaft. In a detent A and B are both open.
 * Clockwise A closes first, then B, then A opens, then B; back it is B that goes first. That is the quadrature table of
 * Bourns' PEC11R, page 1, with its detent at D.
 *
 * Whoever turns the knob does it at a turn in a second, the most at which that document has it work. */
#include "nh_model.h"

#include "model/contact/contact.h"

enum { STEPS = 4 };

typedef struct encoder {
    contact a, b, button;
    int32_t at; /* the detent in which it is, or that it has left */
    int8_t way; /* 1: clockwise, -1, 0: at rest */
    uint8_t step;
    nh_time next;
} encoder;

static int32_t wanted(nh_part *p) {
    double v = nh_stimulus(p, STIM_TURNED);
    v = v > -1e6 ? (v < 1e6 ? v : 1e6) : -1e6;
    return (int32_t)(v + (v < 0 ? -0.5 : 0.5));
}

static nh_time quarter(nh_part *p) {
    return (nh_time)((double)NH_S / nh_param(p, PARAM_DETENTS) / STEPS);
}

static void plan(nh_part *p, const encoder *s) {
    nh_time next = s->next;
    next = s->a.next < next ? s->a.next : next;
    next = s->b.next < next ? s->b.next : next;
    next = s->button.next < next ? s->button.next : next;
    nh_wake_at(p, next);
}

/* The detent lies in the middle of the quarter in which both are open. */
static void leave(nh_part *p, encoder *s) {
    int32_t to = wanted(p);
    s->way = to > s->at ? 1 : to < s->at ? -1 : 0;
    s->step = 0;
    s->next = s->way ? nh_now(p) + quarter(p) / 2 : NH_NEVER;
}

static void turn(nh_part *p, encoder *s) {
    nh_time chatter = contact_time(p, STIM_CHATTER);
    if (s->step == STEPS) {
        s->at += s->way;
        leave(p, s);
        return;
    }
    bool first = s->step % 2 == 0, closes = s->step < 2;
    if (first == (s->way > 0))
        contact_move(p, &s->a, ELEM_A_CLOSED, closes, chatter);
    else
        contact_move(p, &s->b, ELEM_B_CLOSED, closes, chatter);
    s->step++;
    s->next = nh_now(p) + quarter(p) / (s->step == STEPS ? 2 : 1);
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
    contact_put(p, &s->a, ELEM_A_CLOSED, false);
    contact_put(p, &s->b, ELEM_B_CLOSED, false);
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
    if (index == STIM_TURNED && !s->way)
        leave(p, s);
    if (index == STIM_PRESSED)
        contact_move(p, &s->button, ELEM_BUTTON_CLOSED, value >= 0.5, contact_time(p, STIM_BOUNCE));
    plan(p, s);
}

const nh_model encoder_model = {
    .name = "encoder", .state_size = sizeof(encoder), .power = power, .wake = wake, .stimulus = stimulus};
