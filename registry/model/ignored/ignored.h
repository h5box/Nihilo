/* ignored.h - for drivers of motors: says why nothing moves.
 *
 * A driver that sleeps, is disabled or has latched a fault does nothing with its inputs, and from outside that
 * looks like a motor that is broken. So its model says once that it was asked and why it could not. A single pulse
 * says nothing, for it may be a pin that is being put in its place, and neither does a time shorter than IGNORED_FOR.
 *
 *     static const char *const WHY[] = {0, "SLEEP is low", ..};        0 stands for: it works
 *
 *     ignored_step(p, &s->ignored, why)            at each step
 *     next = earlier(next, ignored_steps(p, &s->ignored, WHY))         whenever the model runs
 *
 * or, for inputs that ask by their level, whenever the model runs
 *
 *     next = earlier(next, ignored_ask(p, &s->ignored, asks, why, WHY)) */
#ifndef IGNORED_H
#define IGNORED_H

#include "nh_model.h"

#define IGNORED_FOR (100 * NH_MS)
#define IGNORED_PAUSE (10 * NH_MS) /* pulses that are further apart are not one request */

typedef struct ignored {
    nh_time since, last;
    unsigned steps;
    uint8_t why;
    bool begun, asked, told;
} ignored;

static inline void ignored_step(nh_part *p, ignored *x, unsigned why) {
    if (!why || x->told)
        return;
    if (!x->steps++) {
        x->since = nh_now(p);
        x->why = (uint8_t)why;
    }
}

static inline nh_time ignored_steps(nh_part *p, ignored *x, const char *const *names) {
    if (!x->steps || x->told)
        return NH_NEVER;
    if (nh_now(p) < x->since + IGNORED_FOR)
        return x->since + IGNORED_FOR;
    x->told = x->steps > 1;
    if (x->told)
        nh_note(p, "%u steps came within %d ms while %s: the motor got no current", x->steps,
                (int)(IGNORED_FOR / NH_MS), names[x->why]);
    x->steps = 0;
    return NH_NEVER;
}

static inline nh_time ignored_ask(nh_part *p, ignored *x, bool asks, unsigned why, const char *const *names) {
    nh_time now = nh_now(p);
    if (x->told)
        return NH_NEVER;
    if (x->asked)
        x->last = now;
    if (!why || why != x->why || (!asks && now > x->last + IGNORED_PAUSE))
        x->begun = false;
    x->why = (uint8_t)why;
    x->asked = asks && why;
    if (x->asked && (!x->begun || now > x->last + IGNORED_PAUSE)) {
        x->begun = true;
        x->since = now;
    }
    if (!x->begun)
        return NH_NEVER;
    if (now < x->since + IGNORED_FOR)
        return x->since + IGNORED_FOR;
    x->told = true;
    nh_note(p, "its inputs have asked for current for %d ms while %s: nothing happens", (int)(IGNORED_FOR / NH_MS),
            names[why]);
    return NH_NEVER;
}

#endif
