/* The full bridge of one winding of a stepping motor and the chopper that holds its current. The
 * switches and body diodes are elements of the part's circuit; this opens and closes them and looks
 * at the voltage on the sense resistor.
 *
 * Between two looks the current is taken to change in a straight line: the next look is when it
 * would reach what is waited for, and never later than LOOK. */
#ifndef WINDING_H
#define WINDING_H

#include "nh_model.h"
#include <math.h>

#define LOOK (20 * NH_US)
#define SEEN (500 * NH_NS) /* so long after a change the protection against shorts looks */

enum { OFF, LOW, HIGH };
enum { SLOW, MIXED, FAST }; /* how the current runs down */

typedef struct leg {
    int high_closed, low_closed; /* parameters of the switches */
    int out;                     /* pin */
} leg;

typedef struct kind {
    leg legs[2][2];
    int supply[2], sense[2]; /* pins of each winding */
    nh_time dead;            /* one of a half bridge open, before the other closes */
    nh_time blank;           /* no current is looked at so soon after a change */
    nh_time beat;            /* the chopper's period; 0: a fixed time off */
    double fast;             /* mixed: the share of the beat, or of the time off, that ends the fast part */
    double trip;             /* amperes of the protection against shorts */
    nh_time deglitch;
} kind;

typedef struct winding {
    bool resting;             /* the current runs down */
    bool empty;               /* and has reached zero */
    bool shorted;             /* for good, until winding_off */
    int8_t sign;              /* the way in which it was driven last */
    uint8_t is[2];            /* the switches */
    nh_time closes[2], since; /* end of the dead time; last change of a switch */
    nh_time ends, slow_from;  /* of the rest */
    nh_time short_since, seen_at;
    double seen;
} winding;

static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}

static inline void winding_off(nh_part *p, const kind *k, winding *w, int which) {
    *w = (winding){.since = nh_now(p), .sign = 1};
    for (int i = 0; i < 2; i++) {
        nh_tune(p, k->legs[which][i].high_closed, 0);
        nh_tune(p, k->legs[which][i].low_closed, 0);
    }
}

static inline double winding_amps(nh_part *p, const kind *k, const winding *w, int which) {
    double most = 0, top = nh_volts(p, k->supply[which]), bottom = nh_volts(p, k->sense[which]);
    for (int i = 0; i < 2; i++) {
        double out = nh_volts(p, k->legs[which][i].out);
        if (w->is[i] == HIGH)
            most = fmax(most, (top - out) / nh_param(p, PARAM_HIGH_OHMS));
        if (w->is[i] == LOW)
            most = fmax(most, (out - bottom) / nh_param(p, PARAM_LOW_OHMS));
    }
    return most;
}

/* When `seen` will have reached `goal`, if it goes on as since the last look. */
static inline nh_time winding_wait(winding *w, nh_time now, double seen, double goal) {
    nh_time wait = NH_US;
    if (w->seen_at && now > w->seen_at) {
        double slope = (seen - w->seen) / (double)(now - w->seen_at), until = (goal - seen) / slope;
        wait = slope != 0 && until > 0 && until < (double)LOOK ? (nh_time)until + 50 * NH_NS : LOOK;
    }
    w->seen = seen;
    w->seen_at = now;
    return now + wait;
}

/* `target` is a share of the current at which the sense resistor shows `limit` volts, negative the
 * other way round; `off` is the fixed time off. Tells when to be called again. */
static inline nh_time winding_step(nh_part *p, const kind *k, winding *w, int which, double target, double limit,
                                   int decay, nh_time off) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (w->shorted)
        return next;
    if (w->resting && now >= w->ends) {
        w->resting = false;
        w->seen_at = 0;
    }
    if (!w->resting && target != 0)
        w->sign = target < 0 ? -1 : 1;

    bool settled = now >= w->since + k->blank, trips = target == 0;
    double share = nh_volts(p, k->sense[which]) / fmax(limit, 1e-3);
    if (!w->resting && settled && !trips) {
        if (share >= fabs(target) * 0.9995)
            trips = true;
        else
            next = winding_wait(w, now, share, fabs(target));
    }
    if (!w->resting && w->is[0] && w->is[1]) {
        if (now < w->since + SEEN) {
            next = earlier(next, w->since + SEEN);
        } else if (winding_amps(p, k, w, which) < k->trip) {
            w->short_since = 0;
        } else if (!w->short_since) {
            w->short_since = now;
            next = earlier(next, now + k->deglitch);
        } else if (now >= w->short_since + k->deglitch) {
            winding_off(p, k, w, which);
            w->shorted = true;
            return NH_NEVER;
        }
    }
    if (!w->resting && trips) {
        nh_time begun = k->beat ? now / k->beat * k->beat : now, whole = k->beat ? k->beat : off;
        w->resting = true;
        w->ends = begun + whole;
        w->slow_from = decay == SLOW ? now : decay == FAST ? w->ends : begun + (nh_time)(k->fast * (double)whole);
        w->empty = w->empty && target == 0;
        w->seen_at = 0;
        settled = false;
    } else if (!w->resting) {
        w->empty = false;
    }
    bool fast = w->resting && now < w->slow_from;
    if (fast && !w->empty && settled && w->is[0] && w->is[1] && w->is[0] != w->is[1]) {
        if (share > -0.01)
            w->empty = true;
        else
            next = winding_wait(w, now, share, 0);
    }

    uint8_t want[2] = {LOW, LOW};
    if (!w->resting || (fast && !w->empty)) {
        bool forward = (w->sign > 0) == !w->resting;
        want[0] = forward ? HIGH : LOW, want[1] = forward ? LOW : HIGH;
    } else if (w->empty) {
        want[0] = want[1] = OFF;
    }
    if (w->resting)
        next = earlier(next, fast ? w->slow_from : w->ends);
    for (int i = 0; i < 2; i++) {
        if (w->is[i] != want[i]) {
            if (w->is[i])
                w->closes[i] = now + k->dead;
            w->is[i] = now >= w->closes[i] ? want[i] : OFF;
            nh_tune(p, k->legs[which][i].high_closed, w->is[i] == HIGH);
            nh_tune(p, k->legs[which][i].low_closed, w->is[i] == LOW);
            w->since = now;
            w->seen_at = w->short_since = 0;
        }
        if (w->is[i] != want[i])
            next = earlier(next, w->closes[i]);
    }
    if (now < w->since + k->blank)
        next = earlier(next, w->since + k->blank);
    return next;
}

#endif
