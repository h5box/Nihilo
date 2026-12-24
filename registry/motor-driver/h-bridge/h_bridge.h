/* Two half bridges and what guards them. The switches and body diodes are elements of the part's
 * circuit; this opens and closes them, looks at the current and turns off when it is too high.
 *
 * Between two looks at a current it is taken to change in a straight line: the next look is
 * when it would reach the limit, and never later than LOOK. */
#ifndef H_BRIDGE_H
#define H_BRIDGE_H

#include "nh_model.h"
#include <math.h>

#define LOOK (20 * NH_US)

enum { OFF, LOW, HIGH };
#ifndef BOTH
#define BOTH LOW /* what the outputs do when both inputs are high */
#endif

typedef struct leg {
    int high_closed, low_closed; /* parameters of the switches */
    int out, top, bottom;        /* pins */
    double high_ohms, low_ohms;
} leg;

typedef struct kind {
    leg legs[2];
    nh_time delay;               /* from an input to the switches */
    nh_time dead;                /* one of a half bridge open, before the other closes */
    nh_time blank;               /* no current is looked at so soon after a change */
    nh_time off;                 /* the current limit: how long the current runs down */
    nh_time clock;               /* or, if not 0: until the next beat of this */
    bool mixed;                  /* the first half of `off` against the supply */
    double trip;                 /* amperes of the protection against shorts; 0: none */
    nh_time deglitch, retry;     /* retry 0: for good, until the chip has slept */
    double (*share)(nh_part *p); /* of the current limit that flows, 1 is all; may be missing */
} kind;

enum { QUEUE = 8 };

typedef struct bridge {
    uint8_t shown[2], is[2]; /* what the inputs ask for, and how the switches stand */
    struct {
        nh_time at;
        uint8_t legs[2];
    } queue[QUEUE]; /* on the way from the inputs, oldest first */
    int queued;
    nh_time closes[2]; /* end of the dead time */
    bool chopping, shorted;
    nh_time chop_since, chop_ends, short_since, short_ends, seen_since, seen_at;
    double seen;
} bridge;

static inline void leg_set(nh_part *p, const leg *l, uint8_t state) {
    nh_tune(p, l->high_closed, state == HIGH);
    nh_tune(p, l->low_closed, state == LOW);
}

static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* All open at once, and nothing remembered: asleep, or without a supply. */
static inline void bridge_off(nh_part *p, const kind *k, bridge *b) {
    *b = (bridge){.seen_since = nh_now(p)};
    leg_set(p, &k->legs[0], OFF);
    leg_set(p, &k->legs[1], OFF);
}

static inline void bridge_ask(nh_part *p, const kind *k, bridge *b, uint8_t one, uint8_t two) {
    const uint8_t *last = b->queued ? b->queue[b->queued - 1].legs : b->shown;
    if (last[0] == one && last[1] == two)
        return;
    if (b->queued == QUEUE)
        b->queued--;
    b->queue[b->queued].at = nh_now(p) + k->delay;
    b->queue[b->queued].legs[0] = one;
    b->queue[b->queued++].legs[1] = two;
}

/* The highest current that a closed switch carries, in the direction in which it can hurt. */
static inline double bridge_amps(nh_part *p, const kind *k, const bridge *b) {
    double most = 0;
    for (int i = 0; i < 2; i++) {
        const leg *l = &k->legs[i];
        double out = nh_volts(p, l->out);
        if (b->is[i] == HIGH)
            most = fmax(most, (nh_volts(p, l->top) - out) / l->high_ohms);
        if (b->is[i] == LOW)
            most = fmax(most, (out - nh_volts(p, l->bottom)) / l->low_ohms);
    }
    return most;
}

/* Does what is due and tells when to be called again. */
static inline nh_time bridge_step(nh_part *p, const kind *k, bridge *b) {
    nh_time now = nh_now(p), next = NH_NEVER;
    while (b->queued && b->queue[0].at <= now) {
        b->shown[0] = b->queue[0].legs[0];
        b->shown[1] = b->queue[0].legs[1];
        b->chopping = false;
        b->queued--;
        for (int i = 0; i < b->queued; i++)
            b->queue[i] = b->queue[i + 1];
    }
    if (b->chopping && now >= b->chop_ends)
        b->chopping = false;
    if (b->shorted && k->retry && now >= b->short_ends)
        b->shorted = false;

    bool drives = b->shown[0] != b->shown[1] && b->shown[0] && b->shown[1];
    bool guarded = (k->trip > 0 || k->share) && !b->shorted;
    bool looks = guarded && (b->is[0] || b->is[1]) && now >= b->seen_since + k->blank;
    if (looks) {
        double share = k->share && drives && !b->chopping ? k->share(p) : 0;
        double amps = k->trip > 0 ? bridge_amps(p, k, b) / k->trip : 0;
        if (share > 0.9995) {
            b->chopping = true;
            b->chop_since = now;
            b->chop_ends = k->clock ? (now / k->clock + 1) * k->clock : now + k->off;
        }
        if (amps < 1) {
            b->short_since = 0;
        } else if (!b->short_since) {
            b->short_since = now;
            next = now + k->deglitch;
        } else if (now >= b->short_since + k->deglitch) {
            b->shorted = true;
            b->short_since = 0;
            b->short_ends = now + k->retry;
        }
        double most = fmax(share, amps), rise = most - b->seen;
        nh_time wait = LOOK;
        if (b->seen_at && now > b->seen_at && rise > 0) {
            double until = (1 - share) / rise * (double)(now - b->seen_at);
            wait = until < (double)LOOK ? (nh_time)until + 50 * NH_NS : LOOK;
        }
        if (!b->seen_at)
            wait = NH_US;
        b->seen = most;
        b->seen_at = now;
        next = earlier(next, now + wait);
    }

    uint8_t want[2] = {b->shown[0], b->shown[1]};
    if (b->shorted) {
        want[0] = want[1] = OFF;
        next = k->retry ? b->short_ends : NH_NEVER;
    } else if (b->chopping) {
        nh_time turn = b->chop_since + (b->chop_ends - b->chop_since) / 2;
        if (k->mixed && now < turn) {
            want[0] = b->shown[1], want[1] = b->shown[0];
            next = earlier(next, turn);
        } else {
            want[0] = want[1] = LOW;
        }
        next = earlier(next, b->chop_ends);
    }
    for (int i = 0; i < 2; i++) {
        if (b->is[i] != want[i]) {
            if (b->is[i])
                b->closes[i] = now + k->dead;
            b->is[i] = want[i] && now >= b->closes[i] ? want[i] : OFF;
            leg_set(p, &k->legs[i], b->is[i]);
            b->seen_since = now;
            b->seen_at = 0;
            b->short_since = 0;
        }
        if (b->is[i] != want[i])
            next = earlier(next, b->closes[i]);
    }
    if (guarded && !b->shorted && (b->is[0] || b->is[1]) && now < b->seen_since + k->blank)
        next = earlier(next, b->seen_since + k->blank);
    else if (guarded && !b->shorted && (b->is[0] || b->is[1]))
        next = earlier(next, now + LOOK);
    if (b->queued)
        next = earlier(next, b->queue[0].at);
    return next;
}

#endif
