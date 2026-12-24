/* contact.h - contacts that bounce, for models of switches with more than one of them.
 *
 * A contact is a circuit element `switch`. It follows what moves it at once, and then lets
 * go and comes back a few times until it rests, at the latest after the time given:
 *
 *     contact_move(p, &s->a, ELEM_A_CLOSED, true, 3 * NH_MS);
 *
 * Whoever has one wakes at `next` of each and calls contact_wake() for it, and gives each
 * another `noise` other than 0 when the power comes. */
#ifndef CONTACT_H
#define CONTACT_H

#include "nh_model.h"

typedef struct contact {
    bool closed;  /* at this moment */
    bool goal;    /* in the end */
    uint8_t left; /* changes to come */
    uint32_t noise;
    nh_time rest; /* when the last bounce is over */
    nh_time next; /* change, or NH_NEVER */
} contact;

/* 32 bits that look random (xorshift). */
static inline uint32_t contact_noise(contact *c) {
    c->noise ^= c->noise << 13;
    c->noise ^= c->noise >> 17;
    c->noise ^= c->noise << 5;
    return c->noise;
}

/* The changes to come lie at random distances, the last one at the end. */
static inline void contact_plan(nh_part *p, contact *c) {
    nh_time left = c->rest - nh_now(p);
    if (c->left > 1)
        left = left / c->left * (1 + contact_noise(c) % 15) / 8;
    c->next = c->left ? nh_now(p) + left : NH_NEVER;
}

static inline void contact_set(nh_part *p, contact *c, int element, bool closed) {
    c->closed = closed;
    nh_tune(p, element, closed);
}

/* Without bouncing, as when the power comes. */
static inline void contact_put(nh_part *p, contact *c, int element, bool closed) {
    contact_set(p, c, element, closed);
    c->goal = closed;
    c->left = 0;
    c->next = NH_NEVER;
}

/* To bounce for up to `longest`, and at least a quarter of it. */
static inline void contact_move(nh_part *p, contact *c, int element, bool closed, nh_time longest) {
    if (c->goal == closed)
        return;
    c->goal = closed;
    if (c->closed != closed)
        contact_set(p, c, element, closed);
    nh_time time = longest / 4 + longest * 3 / 4 / 1024 * (contact_noise(c) % 1025);
    c->left = time ? (uint8_t)(2 + 2 * (contact_noise(c) % 4)) : 0;
    c->rest = nh_now(p) + time;
    contact_plan(p, c);
}

static inline void contact_wake(nh_part *p, contact *c, int element) {
    if (c->next > nh_now(p))
        return;
    contact_set(p, c, element, !c->closed);
    c->left--;
    contact_plan(p, c);
}

/* A time out of a stimulus in seconds, up to a second. */
static inline nh_time contact_time(nh_part *p, int stimulus) {
    double seconds = nh_stimulus(p, stimulus);
    return seconds > 0 ? (seconds < 1 ? (nh_time)(seconds * (double)NH_S) : NH_S) : 0;
}

#endif
