/* relay.h - a relay with a coil and one contact, for models of nh_model.h.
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
 *     RELAY_OHMS       of the closed contact, as in the circuit
 *     RELAY_AMPS       direct current that the contact switches
 *     RELAY_DC_VOLTS   direct voltage up to which it does so: above, the arc stays
 *
 * and then `const nh_model name = RELAY_MODEL("name");`.
 *
 * It is the worst relay of its kind: slow, hard to start and hard to stop. A real one may
 * pull in with less, hold with less, and is mostly faster. That the contact bounces is left
 * out, since no datasheet says how long; so is the welding of contacts. The model looks at
 * its coil and contacts every quarter of a millisecond. */
#ifndef RELAY_H
#define RELAY_H

#include "nh_model.h"

#define RELAY_LOOK (250 * NH_US)
/* Less current than this goes out by itself, whatever the voltage. */
#define RELAY_ARC_AMPS 0.4

typedef enum { RELAY_AT_REST, RELAY_PULLING, RELAY_HELD, RELAY_FALLING } relay_phase;

typedef struct relay {
    uint8_t phase;
    bool no, nc;   /* closed */
    nh_time since; /* of the phase */
    double amps;   /* through NO, the mean of some 100 ms: a surge heats little */
    uint8_t said;  /* bits of the list below */
    double broken; /* amps that flowed when NO opened, until that has been judged */
} relay;

/* Faults, each worth reading once. */
enum { RELAY_COIL = 1, RELAY_CARRIES = 2, RELAY_BREAKS = 4, RELAY_ARC = 8 };
static inline bool relay_first(relay *r, uint8_t what) {
    bool is = !(r->said & what);
    r->said |= what;
    return is;
}

static inline double relay_between(nh_part *p, int a, int b) {
    double v = nh_volts(p, a) - nh_volts(p, b);
    return v < 0 ? -v : v;
}

static inline void relay_contact(nh_part *p, relay *r, bool no, bool nc) {
    if (r->no && !no)
        r->broken = relay_between(p, PIN_COM, PIN_NO) / RELAY_OHMS;
    r->no = no;
    r->nc = nc;
    nh_tune(p, ELEM_NO_CLOSED, no);
#ifdef PIN_NC
    nh_tune(p, ELEM_NC_CLOSED, nc);
#endif
}

static inline void relay_enter(nh_part *p, relay *r, relay_phase phase) {
    r->phase = (uint8_t)phase;
    r->since = nh_now(p);
}

static inline void relay_judge(nh_part *p, relay *r, double coil) {
    if (coil > RELAY_MOST && relay_first(r, RELAY_COIL))
        nh_fault(p, "%.1f V at the coil, which stands %.1f V", coil, (double)RELAY_MOST);
    double across = relay_between(p, PIN_COM, PIN_NO);
    double now = r->no ? across / RELAY_OHMS : 0;
    r->amps += (now - r->amps) / 400;
    if (r->amps > RELAY_AMPS && relay_first(r, RELAY_CARRIES))
        nh_fault(p, "%.1f A through the contact, which is made for %.0f A of direct current", r->amps,
                 (double)RELAY_AMPS);
    if (r->broken > RELAY_AMPS && relay_first(r, RELAY_BREAKS))
        nh_fault(p, "it opens with %.1f A, and can break %.0f A of direct current", r->broken, (double)RELAY_AMPS);
    if (!r->no && r->broken > RELAY_ARC_AMPS && across > RELAY_DC_VOLTS && relay_first(r, RELAY_ARC))
        nh_fault(p, "it opens with %.1f A and then has %.1f V across: above %.0f V of direct voltage the arc may stay",
                 r->broken, across, (double)RELAY_DC_VOLTS);
    r->broken = 0;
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
        } else if (r->nc && time >= RELAY_OPERATE / 2) {
            relay_contact(p, r, false, false); /* one opens before the other closes */
        }
        break;
    case RELAY_HELD:
        if (coil <= RELAY_DROP_OUT)
            relay_enter(p, r, RELAY_FALLING);
        break;
    case RELAY_FALLING:
        if (coil >= RELAY_PICK_UP) {
            relay_enter(p, r, r->no ? RELAY_HELD : RELAY_PULLING);
        } else if (time >= RELAY_RELEASE) {
            relay_enter(p, r, RELAY_AT_REST);
            relay_contact(p, r, false, true);
        }
#ifdef PIN_NC
        else if (r->no && time >= RELAY_RELEASE / 2)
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
    ((relay *)state)->broken = 0;
    nh_wake_at(p, nh_now(p) + RELAY_LOOK);
}

#define RELAY_MODEL(label)                                                                                             \
    { .name = label, .state_size = sizeof(relay), .power = relay_power, .wake = relay_wake }

#endif
