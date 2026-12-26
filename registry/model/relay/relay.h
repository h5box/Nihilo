/* relay.h - a relay with a coil and one contact or one that changes over, for models of nh_model.h.
 *
 * The part has the pins COIL1 and COIL2, COM and NO, and NC if it changes over. Its circuit
 * has the coil as an inductor and the contacts as the switches `no` and `nc`. The model of a
 * relay defines, before it includes this file, what its datasheet says:
 *
 *     RELAY_PICK_UP    volts at which every one has pulled in, the maximum
 *     RELAY_DROP_OUT   volts at which every one has let go, the minimum
 *     RELAY_MOST       volts that the coil stands
 *     RELAY_OPERATE    longest time until NO is closed, RELAY_RELEASE until all is as
 *                      without current
 *     RELAY_OHMS       of the closed contact at 1 A, the most of a new one, as in the circuit
 *     RELAY_METAL_OHMS of these the share of terminals and springs, which no current makes less
 *     RELAY_AMPS       direct current that a contact switches, NC like NO
 *     RELAY_DC_VOLTS   direct voltage up to which it does so: above, the arc stays
 *
 * and then `const nh_model name = RELAY_MODEL("name");`.
 *
 * It is the worst relay of its kind: slow, hard to start and hard to stop. A real one may
 * pull in with less, hold with less, and is mostly faster. That the contact bounces is left
 * out, since no datasheet says how long; so is the welding of contacts. The model looks at
 * its coil and contacts every quarter of a millisecond, at an arc more often.
 *
 * What touches is a small spot. Where 0.09 V lie across it silver gets soft and the spot
 * grows, and it stays that large until the contact opens; 0.37 V would melt it (Holm; the
 * numbers are in the table of R. Timsit's tutorial for the workshop BiTS, 2006). So 25 A find
 * 3.6 mohm there, not the 100 of the sheet, which are measured at 1 A.
 *
 * Current of more than some 0.4 A does not end when the contact opens: it goes on as an arc
 * of 12 V, both the least for silver. The arc gets longer with the gap and needs more
 * volts. That these grow evenly within a millisecond, up to a tenth more than the
 * direct voltage which the contact breaks, is an estimate. With less current the arc goes out.
 * What a winding still drives then raises the voltage until the air lets it through, at
 * 327 V at the earliest whatever the gap (the minimum of Paschen); wider gaps take more,
 * which is left out. */
#ifndef RELAY_H
#define RELAY_H

#include "nh_model.h"

#define RELAY_LOOK (250 * NH_US)
/* Less current than this goes out by itself, whatever the voltage. */
#define RELAY_ARC_AMPS 0.4
#define RELAY_SOFT_VOLTS 0.09
#define RELAY_ARC_VOLTS 12.0
#define RELAY_ARC_MOST (1.1 * RELAY_DC_VOLTS)
#define RELAY_ARC_GROWS NH_MS
#define RELAY_AIR_VOLTS 327.0
#define RELAY_AIR_AMPS 1e-3
#define RELAY_ARC_LOOK (2 * NH_US)
/* An arc that burns this long does not go out by itself. A contact that breaks its load is done sooner. */
#define RELAY_ARC_LONG (10 * NH_MS)
#define RELAY_ARC_SLOW (100 * NH_US)

typedef enum { RELAY_AT_REST, RELAY_PULLING, RELAY_HELD, RELAY_FALLING } relay_phase;

typedef struct relay_side {
    bool closed;
    uint8_t said;  /* bits of the list below */
    double amps;   /* the mean of some 100 ms: a surge heats little */
    double broken; /* amps that flowed when it opened, until that has been judged */
    double ohms;   /* of the closed contact or of the arc */
    bool burns;
    nh_time opened, out; /* the arc has gone */
} relay_side;

typedef struct relay {
    uint8_t phase;
    bool coil_told;
    nh_time look;  /* at coil and heat */
    nh_time since; /* of the phase */
    relay_side no, nc;
} relay;

/* Faults, each worth reading once for each contact. */
enum { RELAY_CARRIES = 1, RELAY_BREAKS = 2, RELAY_ARC = 4 };
static inline bool relay_first(relay_side *s, uint8_t what) {
    bool is = !(s->said & what);
    s->said |= what;
    return is;
}

static inline double relay_between(nh_part *p, int a, int b) {
    double v = nh_volts(p, a) - nh_volts(p, b);
    return v < 0 ? -v : v;
}

static inline void relay_side_set(nh_part *p, relay_side *s, int pin, int element, int ohms, bool closed) {
    if (closed == s->closed)
        return;
    s->closed = closed;
    if (closed) {
        s->burns = false;
        s->ohms = RELAY_OHMS;
    } else {
        s->opened = s->out = nh_now(p);
        s->broken = relay_between(p, PIN_COM, pin) / s->ohms;
        s->burns = s->broken > RELAY_ARC_AMPS;
        if (s->burns)
            s->ohms = RELAY_ARC_VOLTS / s->broken;
    }
    nh_tune(p, ohms, s->ohms);
    nh_tune(p, element, closed || s->burns);
}

/* The arc is a resistance that follows its current: across a load that leaves it fewer volts than it needs, it runs
 * away. */
static inline void relay_side_burn(nh_part *p, relay_side *s, int pin, int element, int ohms) {
    if (!s->burns)
        return;
    double amps = relay_between(p, PIN_COM, pin) / s->ohms;
    if (amps < RELAY_AIR_AMPS) {
        s->burns = false;
        s->out = nh_now(p);
        nh_tune(p, element, false);
        return;
    }
    if (amps < RELAY_ARC_AMPS) {
        s->ohms = RELAY_AIR_VOLTS / amps;
        nh_tune(p, ohms, s->ohms);
        return;
    }
    double gap = (double)(nh_now(p) - s->opened) / (double)RELAY_ARC_GROWS;
    s->ohms = (RELAY_ARC_VOLTS + (RELAY_ARC_MOST - RELAY_ARC_VOLTS) * (gap < 1 ? gap : 1)) / amps;
    nh_tune(p, ohms, s->ohms);
}

static inline nh_time relay_side_next(nh_part *p, const relay_side *s) {
    if (!s->burns)
        return NH_NEVER;
    return nh_now(p) + (nh_now(p) - s->opened > RELAY_ARC_LONG ? RELAY_ARC_SLOW : RELAY_ARC_LOOK);
}

static inline void relay_sleep(nh_part *p, relay *r) {
    nh_time no = relay_side_next(p, &r->no), nc = relay_side_next(p, &r->nc), arc = no < nc ? no : nc;
    nh_wake_at(p, arc < r->look ? arc : r->look);
}

static inline void relay_contact(nh_part *p, relay *r, bool no, bool nc) {
    relay_side_set(p, &r->no, PIN_NO, ELEM_NO_CLOSED, ELEM_NO_RON, no);
#ifdef PIN_NC
    relay_side_set(p, &r->nc, PIN_NC, ELEM_NC_CLOSED, ELEM_NC_RON, nc);
#else
    r->nc.closed = nc;
#endif
}

static inline void relay_enter(nh_part *p, relay *r, relay_phase phase) {
    r->phase = (uint8_t)phase;
    r->since = nh_now(p);
}

static inline void relay_side_grow(nh_part *p, relay_side *s, int pin, int ohms) {
    if (!s->closed)
        return;
    double amps = relay_between(p, PIN_COM, pin) / s->ohms;
    if (amps * (s->ohms - RELAY_METAL_OHMS) > 1.01 * RELAY_SOFT_VOLTS) {
        s->ohms = RELAY_METAL_OHMS + RELAY_SOFT_VOLTS / amps;
        nh_tune(p, ohms, s->ohms);
    }
}

static inline void relay_side_judge(nh_part *p, relay_side *s, int pin, const char *name) {
    double across = relay_between(p, PIN_COM, pin);
    s->amps += ((s->closed ? across / s->ohms : 0) - s->amps) / 400;
    if (s->amps > RELAY_AMPS && relay_first(s, RELAY_CARRIES))
        nh_fault(p, "%.1f A through the contact to %s, which is made for %.0f A of direct current", s->amps, name,
                 (double)RELAY_AMPS);
    if (s->broken > RELAY_AMPS && relay_first(s, RELAY_BREAKS))
        nh_fault(p, "%s opens with %.1f A, and can break %.0f A of direct current", name, s->broken,
                 (double)RELAY_AMPS);
    if (s->closed || s->broken <= RELAY_ARC_AMPS) {
        s->broken = 0;
        return;
    }
    nh_time since = nh_now(p) - (s->burns ? s->opened : s->out);
    if (since < (s->burns ? RELAY_ARC_LONG : NH_MS))
        return;
    if ((s->burns || across > RELAY_DC_VOLTS) && relay_first(s, RELAY_ARC))
        nh_fault(p, "%s opens with %.1f A and then has %.1f V across: above %.0f V of direct voltage the arc may stay",
                 name, s->broken, across, (double)RELAY_DC_VOLTS);
    s->broken = 0;
}

static inline void relay_judge(nh_part *p, relay *r, double coil) {
    if (coil > RELAY_MOST && !r->coil_told) {
        r->coil_told = true;
        nh_fault(p, "%.1f V at the coil, which stands %.1f V", coil, (double)RELAY_MOST);
    }
    relay_side_grow(p, &r->no, PIN_NO, ELEM_NO_RON);
    relay_side_judge(p, &r->no, PIN_NO, "NO");
#ifdef PIN_NC
    relay_side_grow(p, &r->nc, PIN_NC, ELEM_NC_RON);
    relay_side_judge(p, &r->nc, PIN_NC, "NC");
#endif
}

static inline void relay_wake(nh_part *p, void *state) {
    relay *r = state;
    relay_side_burn(p, &r->no, PIN_NO, ELEM_NO_CLOSED, ELEM_NO_RON);
#ifdef PIN_NC
    relay_side_burn(p, &r->nc, PIN_NC, ELEM_NC_CLOSED, ELEM_NC_RON);
#endif
    if (nh_now(p) < r->look) {
        relay_sleep(p, r);
        return;
    }
    r->look = nh_now(p) + RELAY_LOOK;
    double coil = relay_between(p, PIN_COIL1, PIN_COIL2);
    nh_time time = nh_now(p) - r->since;
    relay_judge(p, r, coil);
    switch (r->phase) {
    case RELAY_AT_REST:
        if (coil >= RELAY_PICK_UP)
            relay_enter(p, r, RELAY_PULLING);
        break;
    case RELAY_PULLING:
        if (coil < RELAY_PICK_UP) {
            relay_enter(p, r, RELAY_AT_REST);
            relay_contact(p, r, false, true);
        } else if (time >= RELAY_OPERATE) {
            relay_enter(p, r, RELAY_HELD);
            relay_contact(p, r, true, false);
        } else if (r->nc.closed && time >= RELAY_OPERATE / 2) {
            relay_contact(p, r, false, false); /* one opens before the other closes */
        }
        break;
    case RELAY_HELD:
        if (coil <= RELAY_DROP_OUT)
            relay_enter(p, r, RELAY_FALLING);
        break;
    case RELAY_FALLING:
        if (coil >= RELAY_PICK_UP) {
            relay_enter(p, r, r->no.closed ? RELAY_HELD : RELAY_PULLING);
        } else if (time >= RELAY_RELEASE) {
            relay_enter(p, r, RELAY_AT_REST);
            relay_contact(p, r, false, true);
        }
#ifdef PIN_NC
        else if (r->no.closed && time >= RELAY_RELEASE / 2)
            relay_contact(p, r, false, false);
#endif
        break;
    }
    relay_sleep(p, r);
}

static inline void relay_power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    relay *r = state;
    r->no = (relay_side){.closed = true, .ohms = RELAY_OHMS};
    r->nc = (relay_side){.ohms = RELAY_OHMS};
    relay_contact(p, r, false, true);
    r->no.burns = false;
    r->no.broken = 0;
    nh_tune(p, ELEM_NO_CLOSED, false);
    r->look = nh_now(p) + RELAY_LOOK;
    relay_sleep(p, r);
}

#define RELAY_MODEL(label)                                                                                             \
    { .name = label, .state_size = sizeof(relay), .power = relay_power, .wake = relay_wake }

#endif
