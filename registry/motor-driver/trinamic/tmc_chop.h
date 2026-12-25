/* The two ways in which Trinamic's chips hold the current of a winding, SpreadCycle and StealthChop,
 * after chapters 6 and 7 of the TMC2209's datasheet. A coil stands between two half bridges, and the
 * chip sees its current on a resistor to ground and on its transistors.
 *
 * Currents are shares of the one that IRUN = 31 gives at the top of the sine; times are clocks. */
#ifndef TMC_CHOP_H
#define TMC_CHOP_H

#include "model/flying/flying.h"
#include "model/ignored/ignored.h"
#include "nh_model.h"
#include <math.h>

/* The current is taken to go on in a straight line, but not longer than this. */
#define LOOK (20 * NH_US)

enum { OFF, LOW, HIGH };

typedef struct leg {
    int high_closed, low_closed; /* parameters of the switches */
    int out;                     /* pin */
} leg;

static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* Why steps move nothing, for `ignored`. */
enum { WORKS, SLEEPS, DISABLED, NO_TOFF, SHORTED };
static const char *const WHY[] = {0, "it slept", "its enable pin was high", "TOFF in CHOPCONF was 0",
                                  "it was off after a short circuit"};

enum { ON, SLOW1, BACK, SLOW2 };

typedef struct coil {
    uint8_t phase, is[2], shorts;
    bool shorted, open, driven;
    bool to_supply; /* the short that was seen last */
    int8_t sign;
    nh_time begun, since, ends, turns; /* of the cycle, of the phase, end of either, end of the time on */
    nh_time seen_at, short_at;
    double seen;
} coil;

typedef struct chopper {
    leg legs[2];
    int supply, sense;
    double high_volts, low_volts; /* more on a closed transistor is a short */
    nh_time looks_at;             /* so long after a transistor went on */
    /* For transistors outside the chip: brings leg `i` to `is`, with `gates` as its memory. */
    void (*put)(nh_part *p, const struct chopper *k, int i, uint8_t is);
    void *gates;
} chopper;

typedef struct spread {
    nh_time off, blank, sink; /* sink: the hysteresis falls by one step in this time */
    double start, end, step;  /* of the hysteresis, and one step of it, as shares */
} spread;

static inline void coil_set(nh_part *p, const chopper *k, coil *c, uint8_t one, uint8_t two) {
    uint8_t want[2] = {one, two};
    for (int i = 0; i < 2; i++) {
        if (c->is[i] == want[i])
            continue;
        c->is[i] = want[i];
        if (k->put) {
            k->put(p, k, i, want[i]);
            continue;
        }
        nh_tune(p, k->legs[i].high_closed, want[i] == HIGH);
        nh_tune(p, k->legs[i].low_closed, want[i] == LOW);
    }
}

static inline void coil_off(nh_part *p, const chopper *k, coil *c) {
    coil_set(p, k, c, OFF, OFF);
    *c = (coil){.sign = 1};
}

/* The current through the transistor to ground of the side that is low, in amperes. */
static inline double coil_amps(nh_part *p, const chopper *k, const coil *c, double low_ohms) {
    int low = c->is[0] == LOW ? 0 : 1;
    return (nh_volts(p, k->legs[low].out) - nh_volts(p, k->sense)) / low_ohms;
}

/* Too much on a closed transistor: a short to ground or to the supply. */
static inline bool coil_short(nh_part *p, const chopper *k, coil *c) {
    for (int i = 0; i < 2; i++) {
        double out = nh_volts(p, k->legs[i].out);
        bool ground = c->is[i] == HIGH && nh_volts(p, k->supply) - out > k->high_volts;
        bool supply = c->is[i] == LOW && out - nh_volts(p, k->sense) > k->low_volts;
        if (ground || supply) {
            c->to_supply = supply;
            return true;
        }
    }
    return false;
}

#define SHORT_TIME (1300 * NH_NS)

/* Looks as long as transistors are on: every now and then while the current only goes round, more often while the
 * supply drives it. A short opens the coil for the rest of the phase, the third one in a row for good. */
static inline bool coil_guard(nh_part *p, const chopper *k, coil *c, nh_time *next) {
    nh_time now = nh_now(p);
    if (c->open)
        return true;
    if (now < c->since + k->looks_at) {
        *next = earlier(*next, c->since + k->looks_at);
        return false;
    }
    if (!coil_short(p, k, c)) {
        nh_time pause = c->phase == ON || k->looks_at > LOOK / 4 ? k->looks_at : LOOK / 4;
        *next = earlier(*next, now + pause);
        return false;
    }
    c->shorts = now - c->short_at < NH_MS ? c->shorts + 1 : 1;
    c->short_at = now;
    c->open = true;
    coil_set(p, k, c, OFF, OFF);
    if (c->shorts >= 3) {
        bool to_supply = c->to_supply;
        coil_off(p, k, c);
        c->shorted = true;
        c->to_supply = to_supply;
    }
    return true;
}

static inline void coil_phase(coil *c, uint8_t phase, nh_time now) {
    c->phase = phase;
    c->since = now;
    c->seen_at = 0;
    c->open = false;
}

/* `share` is the current with the sign of `target`. */
static inline nh_time coil_spread(nh_part *p, const chopper *k, coil *c, double target, double share, const spread *s) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (c->shorted)
        return next;
    if (!c->driven) {
        c->driven = true;
        c->begun = now;
        coil_phase(c, ON, now);
    }
    double hysteresis = fmax(s->end, s->start - (double)((now - c->begun) / s->sink) * s->step);
    bool settled = now >= c->since + s->blank, over = coil_guard(p, k, c, &next);
    if (c->shorted)
        return NH_NEVER;
    if (c->phase == ON) {
        if (!settled && !over) {
            next = earlier(next, c->since + s->blank);
        } else if (over || share >= fabs(target) + hysteresis || (target < 0) != (c->sign < 0)) {
            /* The last: the sine went through zero while the coil was still driven the old way. */
            coil_phase(c, SLOW1, now);
            c->open = over;
        } else {
            nh_time wait = LOOK;
            if (c->seen_at && share > c->seen) {
                double until = (fabs(target) + hysteresis - share) / (share - c->seen) * (double)(now - c->seen_at);
                wait = until < (double)LOOK ? (nh_time)until + 50 * NH_NS : LOOK;
            }
            next = earlier(next, now + (c->seen_at ? wait : NH_US));
            c->seen = share;
            c->seen_at = now;
        }
    } else if (c->phase == BACK) {
        if (!settled) {
            next = earlier(next, c->since + s->blank);
        } else if (share <= fabs(target) - hysteresis) {
            coil_phase(c, SLOW2, now);
        } else {
            nh_time wait = LOOK;
            if (c->seen_at && share < c->seen) {
                double until = (share - fabs(target) + hysteresis) / (c->seen - share) * (double)(now - c->seen_at);
                wait = until < (double)LOOK ? (nh_time)until + 50 * NH_NS : LOOK;
            }
            next = earlier(next, now + (c->seen_at ? wait : NH_US));
            c->seen = share;
            c->seen_at = now;
        }
    } else if (now >= c->since + s->off) {
        if (c->phase == SLOW2)
            c->begun = now;
        coil_phase(c, c->phase == SLOW1 ? BACK : ON, now);
        next = now + s->blank;
    }
    if (c->phase == ON && c->since == now) {
        c->sign = target < 0 ? -1 : 1;
        next = earlier(now + k->looks_at, now + s->blank);
    }
    if (c->phase == SLOW1 || c->phase == SLOW2)
        next = earlier(next, c->since + s->off);
    if (c->since == now)
        next = earlier(next, now + k->looks_at);
    bool forward = (c->sign > 0) == (c->phase == ON);
    if (c->open)
        coil_set(p, k, c, OFF, OFF);
    else if (c->phase == ON || c->phase == BACK)
        coil_set(p, k, c, forward ? HIGH : LOW, forward ? LOW : HIGH);
    else
        coil_set(p, k, c, LOW, LOW);
    return next;
}

/* One period of the voltage chopper: on for `duty`, then both ends at ground. When the time on ends,
 * `measured` gets the current with the sign of the drive, if the time was longer than the blanking. */
static inline nh_time coil_stealth(nh_part *p, const chopper *k, coil *c, double duty, double share, nh_time period,
                                   nh_time blank, double *measured) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (c->shorted)
        return next;
    bool over = c->driven && coil_guard(p, k, c, &next);
    if (c->shorted)
        return NH_NEVER;
    if (c->phase == ON && c->driven && (now >= c->turns || over)) {
        if (now >= c->since + blank && !over)
            *measured = share;
        coil_phase(c, SLOW1, now);
        c->open = over;
        next = now + k->looks_at;
        if (!over)
            coil_set(p, k, c, LOW, LOW);
    }
    if (!c->driven || now >= c->ends) {
        nh_time begin = now / period * period;
        c->driven = true;
        c->ends = begin + period;
        c->turns = begin + (nh_time)(fmin(fabs(duty), 1) * (double)period);
        c->sign = duty < 0 ? -1 : 1;
        coil_phase(c, c->turns > now ? ON : SLOW1, now);
        if (c->phase == ON)
            coil_set(p, k, c, duty > 0 ? HIGH : LOW, duty > 0 ? LOW : HIGH);
        else
            coil_set(p, k, c, LOW, LOW);
        next = c->since + k->looks_at;
    }
    return earlier(next, c->phase == ON ? c->turns : c->ends);
}

#endif
