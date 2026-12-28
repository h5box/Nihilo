/* One or two contacts that join a middle one with one of two others: a slide switch, where a stimulus `position` is 1
 * at the side of ONE, or a limit switch, whose `pressed` joins COM with NO and leaves NC. What was closed opens before
 * the other closes, `travel` later; then that one bounces. */
#include "nh_model.h"

#include "model/contact/contact.h"

#ifdef STIM_PRESSED
#define MOVED STIM_PRESSED
#else
#define MOVED STIM_POSITION
#endif

/* Pairs: the one that is closed at 1, then that at 0. */
#ifdef ELEM_ONE_B_CLOSED
enum { CONTACTS = 4 };
static const int ELEMENT[CONTACTS] = {ELEM_ONE_CLOSED, ELEM_THREE_CLOSED, ELEM_ONE_B_CLOSED, ELEM_THREE_B_CLOSED};
#else
enum { CONTACTS = 2 };
static const int ELEMENT[CONTACTS] = {ELEM_ONE_CLOSED, ELEM_THREE_CLOSED};
#endif

typedef struct changeover {
    contact contacts[CONTACTS];
    bool to_one;   /* where it was moved */
    nh_time lands; /* there, or NH_NEVER */
} changeover;

static bool closed_at(int i, bool to_one) {
    return (i % 2 == 0) == to_one;
}

static void plan(nh_part *p, const changeover *s) {
    nh_time next = s->lands;
    for (int i = 0; i < CONTACTS; i++)
        next = s->contacts[i].next < next ? s->contacts[i].next : next;
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    changeover *s = state;
    if (!on)
        return;
    s->to_one = nh_stimulus(p, MOVED) >= 0.5;
    s->lands = NH_NEVER;
    for (int i = 0; i < CONTACTS; i++) {
        s->contacts[i].noise = 0x9e3779b9 + 0x7f4a7c15 * (uint32_t)i;
        contact_put(p, &s->contacts[i], ELEMENT[i], closed_at(i, s->to_one));
    }
    plan(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    changeover *s = state;
    bool to_one = value >= 0.5;
    if (index != MOVED || to_one == s->to_one)
        return;
    s->to_one = to_one;
    s->lands = nh_now(p) + contact_time(p, STIM_TRAVEL);
    for (int i = 0; i < CONTACTS; i++)
        contact_put(p, &s->contacts[i], ELEMENT[i], false);
    plan(p, s);
}

static void wake(nh_part *p, void *state) {
    changeover *s = state;
    for (int i = 0; i < CONTACTS; i++)
        contact_wake(p, &s->contacts[i], ELEMENT[i]);
    if (s->lands <= nh_now(p)) {
        s->lands = NH_NEVER;
        for (int i = 0; i < CONTACTS; i++)
            if (closed_at(i, s->to_one))
                contact_move(p, &s->contacts[i], ELEMENT[i], true, contact_time(p, STIM_BOUNCE));
    }
    plan(p, s);
}

const nh_model changeover_model = {
    .name = "changeover", .state_size = sizeof(changeover), .power = power, .wake = wake, .stimulus = stimulus};
