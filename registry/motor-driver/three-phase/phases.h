/* Three half bridges with their transistors in the chip. The switches and body diodes are elements
 * of the part's circuit; this opens and closes them and watches the currents.
 *
 * Between two looks at a current it is taken to change in a straight line: the next look is when
 * it would reach the limit, and never later than LOOK. */
#ifndef PHASES_H
#define PHASES_H

#include "model/ignored/ignored.h"
#include "nh_model.h"

#define LOOK (5 * NH_US)
#define PHASES 3

enum { OPEN, LOW, HIGH };

typedef struct leg {
    int high_closed, low_closed; /* parameters of the switches */
    int out, bottom;             /* pins */
} leg;

typedef struct guard {
    nh_time delay;    /* from an input to the switches */
    nh_time dead;     /* both open, before the other one closes */
    nh_time blank;    /* no current is looked at so soon after a change */
    nh_time deglitch; /* how long it has to be too high */
    double trip;      /* amperes; 0: nobody watches */
} guard;

enum { QUEUE = 8 };

typedef struct phases {
    struct {
        nh_time at;
        uint8_t asked[PHASES];
    } queue[QUEUE]; /* on the way from the inputs, oldest first */
    int queued;
    uint8_t asked[PHASES], is[PHASES];
    nh_time changed[PHASES], over_since[PHASES], seen_at;
    double amps[PHASES]; /* out of the chip, through the transistor that is closed */
    uint8_t over;        /* too much current: bit 2 k the high side of phase k, 2 k + 1 the low one */
} phases;

static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}

static inline void phases_ask(nh_part *p, const guard *g, phases *s, const uint8_t asked[PHASES]) {
    const uint8_t *last = s->queued ? s->queue[s->queued - 1].asked : s->asked;
    if (last[0] == asked[0] && last[1] == asked[1] && last[2] == asked[2])
        return;
    if (s->queued == QUEUE)
        s->queued--;
    s->queue[s->queued].at = nh_now(p) + g->delay;
    for (int k = 0; k < PHASES; k++)
        s->queue[s->queued].asked[k] = asked[k];
    s->queued++;
}

/* All open at once and nothing remembered. */
static inline void phases_off(nh_part *p, const leg legs[PHASES], phases *s) {
    *s = (phases){0};
    for (int k = 0; k < PHASES; k++) {
        nh_tune(p, legs[k].high_closed, 0);
        nh_tune(p, legs[k].low_closed, 0);
        s->over_since[k] = NH_NEVER;
        s->changed[k] = nh_now(p);
    }
}

/* What has come through from the inputs by now; true if it has changed. */
static inline bool phases_arrive(nh_part *p, phases *s) {
    bool new = false;
    while (s->queued && s->queue[0].at <= nh_now(p)) {
        for (int k = 0; k < PHASES; k++)
            s->asked[k] = s->queue[0].asked[k];
        s->queued--;
        for (int i = 0; i < s->queued; i++)
            s->queue[i] = s->queue[i + 1];
        new = true;
    }
    return new;
}

/* Looks at the currents and sets `over`. Tells when to look again. */
static inline nh_time phases_watch(nh_part *p, const leg legs[PHASES], const guard *g, phases *s, int top) {
    nh_time now = nh_now(p), next = NH_NEVER;
    double all = nh_volts(p, top);
    s->over = 0;
    for (int k = 0; k < PHASES; k++) {
        double before = s->amps[k], out = nh_volts(p, legs[k].out);
        s->amps[k] = s->is[k] == HIGH  ? (all - out) / nh_param(p, PARAM_HIGH_OHMS)
                     : s->is[k] == LOW ? (nh_volts(p, legs[k].bottom) - out) / nh_param(p, PARAM_LOW_OHMS)
                                       : 0;
        if (s->is[k] == OPEN)
            continue;
        next = earlier(next, now + LOOK);
        nh_time open_eyes = s->changed[k] + g->blank;
        if (g->trip <= 0 || now < open_eyes) {
            s->over_since[k] = NH_NEVER;
            if (g->trip > 0)
                next = earlier(next, open_eyes);
            continue;
        }
        double most = s->is[k] == HIGH ? s->amps[k] : -s->amps[k];
        double rise = most - (s->is[k] == HIGH ? before : -before);
        if (most < g->trip) {
            s->over_since[k] = NH_NEVER;
            if (s->seen_at <= s->changed[k]) {
                next = earlier(next, now + NH_US);
            } else if (now > s->seen_at && rise > 0) {
                double until = (g->trip - most) / rise * (double)(now - s->seen_at);
                if (until < (double)LOOK)
                    next = earlier(next, now + (nh_time)until + 50 * NH_NS);
            }
            continue;
        }
        if (s->over_since[k] == NH_NEVER)
            s->over_since[k] = now;
        if (now >= s->over_since[k] + g->deglitch)
            s->over |= (uint8_t)(s->is[k] == HIGH ? 1u << 2 * k : 2u << 2 * k);
        else
            next = earlier(next, s->over_since[k] + g->deglitch);
    }
    s->seen_at = now;
    return next;
}

/* Moves the switches towards `want` and tells when to be called again. */
static inline nh_time phases_move(nh_part *p, const leg legs[PHASES], const guard *g, phases *s,
                                  const uint8_t want[PHASES]) {
    nh_time now = nh_now(p), next = s->queued ? s->queue[0].at : NH_NEVER;
    for (int k = 0; k < PHASES; k++) {
        if (s->is[k] == want[k])
            continue;
        if (s->is[k] != OPEN) {
            s->is[k] = OPEN;
            s->changed[k] = now;
        }
        if (want[k] != OPEN && now >= s->changed[k] + g->dead) {
            s->is[k] = want[k];
            s->changed[k] = now;
            next = earlier(next, now + g->blank + 50 * NH_NS);
        }
        nh_tune(p, legs[k].high_closed, s->is[k] == HIGH);
        nh_tune(p, legs[k].low_closed, s->is[k] == LOW);
        if (s->is[k] != want[k])
            next = earlier(next, s->changed[k] + g->dead);
    }
    return next;
}

#endif
