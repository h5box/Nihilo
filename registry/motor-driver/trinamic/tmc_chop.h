/* The two ways in which Trinamic's chips hold the current of a winding, SpreadCycle and StealthChop,
 * after chapters 6 and 7 of the TMC2209's datasheet. A coil stands between two half bridges, and the
 * chip sees its current on a resistor to ground and on its transistors.
 *
 * Currents are shares of the one that IRUN = 31 gives at the top of the sine; times are clocks. */
#ifndef TMC_CHOP_H
#define TMC_CHOP_H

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

enum { ON, SLOW1, BACK, SLOW2 };

typedef struct coil {
    uint8_t phase, is[2], shorts;
    bool shorted, checked, driven;
    bool to_supply; /* the short that was seen last */
    int8_t sign;
    nh_time begun, since, ends, turns; /* of the cycle, of the phase, end of either, end of the time on */
    nh_time seen_at;
    double seen;
} coil;

typedef struct chopper {
    leg legs[2];
    int supply, sense;
    double high_ohms, low_ohms;
    double most_amps; /* in a transistor; 0: the chip compares volts, see coil_short() */
    nh_time looks_at; /* so long after a transistor went on */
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
        nh_tune(p, k->legs[i].high_closed, want[i] == HIGH);
        nh_tune(p, k->legs[i].low_closed, want[i] == LOW);
    }
}

static inline void coil_off(nh_part *p, const chopper *k, coil *c) {
    coil_set(p, k, c, OFF, OFF);
    *c = (coil){.sign = 1};
}

/* The current through the transistor to ground of the side that is low, in amperes. */
static inline double coil_amps(nh_part *p, const chopper *k, const coil *c) {
    int low = c->is[0] == LOW ? 0 : 1;
    return (nh_volts(p, k->legs[low].out) - nh_volts(p, k->sense)) / k->low_ohms;
}

/* Too much on a closed transistor: a short to ground or to the supply. */
static inline bool coil_short(nh_part *p, const chopper *k, coil *c) {
    double high = k->most_amps > 0 ? k->most_amps * k->high_ohms : 2.5;
    double low = k->most_amps > 0 ? k->most_amps * k->low_ohms : 2;
    for (int i = 0; i < 2; i++) {
        double out = nh_volts(p, k->legs[i].out);
        bool ground = c->is[i] == HIGH && nh_volts(p, k->supply) - out > high;
        bool supply = c->is[i] == LOW && out - nh_volts(p, k->sense) > low;
        if (ground || supply) {
            c->to_supply = supply;
            return true;
        }
    }
    return false;
}

#define SHORT_TIME (1300 * NH_NS)

/* Looks once in each time on; the third short in a row ends it. True if this time on is over. */
static inline bool coil_guard(nh_part *p, const chopper *k, coil *c, nh_time *next) {
    nh_time now = nh_now(p);
    if (now < c->since + k->looks_at) {
        *next = earlier(*next, c->since + k->looks_at);
        return false;
    }
    bool first = !c->checked;
    c->checked = true;
    if (!coil_short(p, k, c)) {
        /* A short may come later, while the transistors are on. */
        *next = earlier(*next, now + k->looks_at);
        if (first)
            c->shorts = 0;
        return false;
    }
    if (++c->shorts >= 3) {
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
    c->checked = false;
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
    bool settled = now >= c->since + s->blank;
    if (c->phase == ON) {
        bool over = coil_guard(p, k, c, &next);
        if (c->shorted)
            return NH_NEVER;
        if (!settled) {
            next = earlier(next, c->since + s->blank);
        } else if (over || share >= fabs(target) + hysteresis) {
            coil_phase(c, SLOW1, now);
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
            next = c->since + s->blank;
        } else if (share <= fabs(target) - hysteresis) {
            coil_phase(c, SLOW2, now);
        } else {
            nh_time wait = LOOK;
            if (c->seen_at && share < c->seen) {
                double until = (share - fabs(target) + hysteresis) / (c->seen - share) * (double)(now - c->seen_at);
                wait = until < (double)LOOK ? (nh_time)until + 50 * NH_NS : LOOK;
            }
            next = now + (c->seen_at ? wait : NH_US);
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
        next = c->since + s->off;
    bool forward = (c->sign > 0) == (c->phase == ON);
    if (c->phase == ON || c->phase == BACK)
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
    if (c->phase == ON && c->driven && now < c->turns) {
        bool over = coil_guard(p, k, c, &next);
        if (c->shorted)
            return next;
        if (over)
            c->turns = now;
    }
    if (c->phase == ON && c->driven && now >= c->turns) {
        if (now >= c->since + blank)
            *measured = share;
        c->phase = SLOW1;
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
        if (c->phase == ON)
            next = c->since + k->looks_at;
    }
    return earlier(next, c->phase == ON ? c->turns : c->ends);
}

#endif
