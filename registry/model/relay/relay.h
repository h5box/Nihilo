/* relay.h - a relay with a coil and one contact or one that changes over, for models of nh_model.h.
 *
 * The part has the pins COIL1 and COIL2, COM and NO, and NC if it changes over. Its circuit
 * has the coil as an inductor and the contacts as the switches `no` and `nc`. With two poles the second
 * has the pins COM2, NO2 and NC2 and the switches `no2` and `nc2`, and moves with the first. The model of a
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
 *     RELAY_DC_VOLTS   direct voltage up to which it does so: above, the arc stays. The switches of its circuit have
 *                      the same as `arc`
 *
 * and then `const nh_model name = RELAY_MODEL("name");`.
 *
 * It is the worst relay of its kind: slow, hard to start and hard to stop. A real one may
 * pull in with less, hold with less, and is mostly faster. That the contact bounces is left
 * out, since no datasheet says how long; so is the welding of contacts. The model looks at
 * its coil and contacts every quarter of a millisecond.
 *
 * What touches is a small spot. Where 0.09 V lie across it silver gets soft and the spot
 * grows, and it stays that large until the contact opens; 0.37 V would melt it (Holm; the
 * numbers are in the table of R. Timsit's tutorial for the workshop BiTS, 2006). So 25 A find
 * 3.6 mohm there, not the 100 of the sheet, which are measured at 1 A. */
#ifndef RELAY_H
#define RELAY_H

#include "nh_model.h"

#define RELAY_LOOK (250 * NH_US)
/* Less current than this goes out by itself, whatever the voltage. */
#define RELAY_ARC_AMPS 0.4
#define RELAY_SOFT_VOLTS 0.09
/* An arc that burns this long does not go out by itself. That of a winding whose supply the contact breaks is gone
 * sooner. */
#define RELAY_APART (10 * NH_MS)

typedef enum { RELAY_AT_REST, RELAY_PULLING, RELAY_HELD, RELAY_FALLING } relay_phase;

typedef struct relay_side {
    bool closed;
    uint8_t said;  /* bits of the list below */
    double amps;   /* the mean of some 100 ms: a surge heats little */
    double broken; /* amps that flowed when it opened, until that has been judged */
    nh_time opened;
    double ohms; /* of the closed contact */
} relay_side;

typedef struct relay {
    uint8_t phase;
    bool coil_told;
    nh_time since; /* of the phase */
    relay_side no, nc;
#ifdef PIN_NO2
    relay_side no2, nc2;
#endif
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

static inline void relay_side_set(nh_part *p, relay_side *s, int com, int pin, int element, int ohms, bool closed) {
    if (s->closed && !closed) {
        s->broken = relay_between(p, com, pin) / s->ohms;
        s->opened = nh_now(p);
    } else if (closed && !s->closed) {
        s->ohms = RELAY_OHMS;
        nh_tune(p, ohms, s->ohms);
    }
    s->closed = closed;
    nh_tune(p, element, closed);
}

static inline void relay_contact(nh_part *p, relay *r, bool no, bool nc) {
    relay_side_set(p, &r->no, PIN_COM, PIN_NO, ELEM_NO_CLOSED, ELEM_NO_RON, no);
#ifdef PIN_NC
    relay_side_set(p, &r->nc, PIN_COM, PIN_NC, ELEM_NC_CLOSED, ELEM_NC_RON, nc);
#else
    r->nc.closed = nc;
#endif
#ifdef PIN_NO2
    relay_side_set(p, &r->no2, PIN_COM2, PIN_NO2, ELEM_NO2_CLOSED, ELEM_NO2_RON, no);
#endif
#ifdef PIN_NC2
    relay_side_set(p, &r->nc2, PIN_COM2, PIN_NC2, ELEM_NC2_CLOSED, ELEM_NC2_RON, nc);
#endif
}

static inline void relay_enter(nh_part *p, relay *r, relay_phase phase) {
    r->phase = (uint8_t)phase;
    r->since = nh_now(p);
}

static inline void relay_side_grow(nh_part *p, relay_side *s, int com, int pin, int ohms) {
    if (!s->closed)
        return;
    double amps = relay_between(p, com, pin) / s->ohms;
    if (amps * (s->ohms - RELAY_METAL_OHMS) > 1.01 * RELAY_SOFT_VOLTS) {
        s->ohms = RELAY_METAL_OHMS + RELAY_SOFT_VOLTS / amps;
        nh_tune(p, ohms, s->ohms);
    }
}

static inline void relay_side_judge(nh_part *p, relay_side *s, int com, int pin, const char *name) {
    double across = relay_between(p, com, pin);
    s->amps += ((s->closed ? across / s->ohms : 0) - s->amps) / 400;
    if (s->amps > RELAY_AMPS && relay_first(s, RELAY_CARRIES))
        nh_fault(p, "%.1f A through the contact to %s, which is made for %.0f A of direct current", s->amps, name,
                 (double)RELAY_AMPS);
    if (s->broken > RELAY_AMPS && relay_first(s, RELAY_BREAKS))
        nh_fault(p, "%s opens with %.1f A, and can break %.0f A of direct current", name, s->broken,
                 (double)RELAY_AMPS);
    if (!s->closed && nh_now(p) - s->opened < RELAY_APART)
        return;
    /* An arc that still burns has the volts of the open contact, one that went out leaves those of the supply. */
    if (!s->closed && s->broken > RELAY_ARC_AMPS && across > RELAY_DC_VOLTS && relay_first(s, RELAY_ARC))
        nh_fault(p, "%s opens with %.1f A and then has %.1f V across: above %.0f V of direct voltage the arc may stay",
                 name, s->broken, across, (double)RELAY_DC_VOLTS);
    s->broken = 0;
}

static inline void relay_judge(nh_part *p, relay *r, double coil) {
    if (coil > RELAY_MOST && !r->coil_told) {
        r->coil_told = true;
        nh_fault(p, "%.1f V at the coil, which stands %.1f V", coil, (double)RELAY_MOST);
    }
    relay_side_grow(p, &r->no, PIN_COM, PIN_NO, ELEM_NO_RON);
    relay_side_judge(p, &r->no, PIN_COM, PIN_NO, "NO");
#ifdef PIN_NC
    relay_side_grow(p, &r->nc, PIN_COM, PIN_NC, ELEM_NC_RON);
    relay_side_judge(p, &r->nc, PIN_COM, PIN_NC, "NC");
#endif
#ifdef PIN_NO2
    relay_side_grow(p, &r->no2, PIN_COM2, PIN_NO2, ELEM_NO2_RON);
    relay_side_judge(p, &r->no2, PIN_COM2, PIN_NO2, "NO2");
#endif
#ifdef PIN_NC2
    relay_side_grow(p, &r->nc2, PIN_COM2, PIN_NC2, ELEM_NC2_RON);
    relay_side_judge(p, &r->nc2, PIN_COM2, PIN_NC2, "NC2");
#endif
}

static inline void relay_wake(nh_part *p, void *state) {
    relay *r = state;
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
    nh_wake_at(p, nh_now(p) + RELAY_LOOK);
}

static inline void relay_power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    relay_contact(p, state, false, true);
    ((relay *)state)->no.broken = ((relay *)state)->nc.broken = 0;
#ifdef PIN_NO2
    ((relay *)state)->no2.broken = ((relay *)state)->nc2.broken = 0;
#endif
    nh_wake_at(p, nh_now(p) + RELAY_LOOK);
}

#define RELAY_MODEL(label)                                                                                             \
    { .name = label, .state_size = sizeof(relay), .power = relay_power, .wake = relay_wake }

#endif
