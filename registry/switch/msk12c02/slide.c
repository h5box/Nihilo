/* A slide switch that joins its middle contact with one of the two outer ones. How long it
 * bounces and moves are estimates, see package.nhl. With `shorting` the contact that it goes
 * to closes at once and the other opens when it has arrived, so that for a while all three are one. */
#include "nh_model.h"

#include <math.h>

#include "model/contact/contact.h"

/* Two resistors that pull push less into each other. A short circuit pushes more, even behind a
 * regulator that gives way to one. */
#define SHORT_AMPS 0.02
/* Of a shorting one, as in its package. */
#define CONTACT_OHMS 0.03

typedef struct slide {
    contact one, three;
    bool to_one;   /* where the finger has pushed it */
    nh_time lands; /* there, or NH_NEVER */
    nh_time looks; /* at the current between the outer ones, or NH_NEVER */
    bool said;
} slide;

static bool shorting(nh_part *p) {
    return nh_param(p, PARAM_SHORTING) > 0;
}

static void plan(nh_part *p, const slide *s) {
    nh_time next = s->lands < s->looks ? s->lands : s->looks;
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
    s->lands = s->looks = NH_NEVER;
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
    s->lands = nh_now(p) + contact_time(p, STIM_TRAVEL);
    if (shorting(p)) {
        if (to_one)
            contact_move(p, &s->one, ELEM_ONE_CLOSED, true, contact_time(p, STIM_BOUNCE));
        else
            contact_move(p, &s->three, ELEM_THREE_CLOSED, true, contact_time(p, STIM_BOUNCE));
        s->looks = nh_now(p) + 100 * NH_US;
    } else {
        contact_put(p, &s->one, ELEM_ONE_CLOSED, false);
        contact_put(p, &s->three, ELEM_THREE_CLOSED, false);
    }
    plan(p, s);
}

/* The same current flows through both contacts only if it goes from one side to the other. */
static void look(nh_part *p, slide *s) {
    s->looks = NH_NEVER;
    if (s->said || !s->one.closed || !s->three.closed)
        return;
    double in = (nh_volts(p, PIN_ONE) - nh_volts(p, PIN_COM)) / CONTACT_OHMS;
    double out = (nh_volts(p, PIN_COM) - nh_volts(p, PIN_THREE)) / CONTACT_OHMS;
    double amps = in * out <= 0 ? 0 : fabs(in) < fabs(out) ? fabs(in) : fabs(out);
    if (amps < SHORT_AMPS)
        return;
    s->said = true;
    nh_fault(p,
             "it joins all three contacts for a moment while it moves, and %.1f A flow from %s to %s: they must not be "
             "two supplies, nor a supply and ground",
             amps, in > 0 ? "ONE" : "THREE", in > 0 ? "THREE" : "ONE");
}

static void wake(nh_part *p, void *state) {
    slide *s = state;
    if (s->looks <= nh_now(p))
        look(p, s);
    contact_wake(p, &s->one, ELEM_ONE_CLOSED);
    contact_wake(p, &s->three, ELEM_THREE_CLOSED);
    if (s->lands <= nh_now(p)) {
        s->lands = NH_NEVER;
        nh_time bounce = contact_time(p, STIM_BOUNCE);
        if (shorting(p) && s->to_one)
            contact_move(p, &s->three, ELEM_THREE_CLOSED, false, bounce);
        else if (shorting(p))
            contact_move(p, &s->one, ELEM_ONE_CLOSED, false, bounce);
        else if (s->to_one)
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
