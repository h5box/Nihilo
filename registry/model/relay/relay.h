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
 *     RELAY_NC_AMPS    optional: separate direct-current limit for NC (defaults to RELAY_AMPS)
 *     RELAY_NC_DC_VOLTS optional: separate DC-voltage limit for NC (defaults to RELAY_DC_VOLTS)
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

#ifndef RELAY_NC_AMPS
#define RELAY_NC_AMPS RELAY_AMPS
#endif
#ifndef RELAY_NC_DC_VOLTS
#define RELAY_NC_DC_VOLTS RELAY_DC_VOLTS
#endif

typedef enum { RELAY_AT_REST, RELAY_PULLING, RELAY_HELD, RELAY_FALLING } relay_phase;

typedef struct relay {
    uint8_t phase;
    bool no, nc;      /* closed */
    nh_time since;    /* of the phase */
    double amps;      /* through NO, the mean of some 100 ms: a surge heats little */
    double nc_amps;   /* through NC, same */
    uint8_t said;     /* bits of the list below */
    double broken;    /* amps that flowed when NO opened, until that has been judged */
    double nc_broken; /* amps that flowed when NC opened, until that has been judged */
} relay;

/* Faults, each worth reading once. */
enum {
    RELAY_COIL = 1,
    RELAY_CARRIES = 2,
    RELAY_BREAKS = 4,
    RELAY_ARC = 8,
    RELAY_NC_CARRIES = 16,
    RELAY_NC_BREAKS = 32,
    RELAY_NC_ARC = 64
};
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
#ifdef PIN_NC
    if (r->nc && !nc)
        r->nc_broken = relay_between(p, PIN_COM, PIN_NC) / RELAY_OHMS;
#endif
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

static inline void relay_judge_contact(nh_part *p, relay *r, bool closed, int pin, double *amps, double *broken,
                                       double max_amps, double max_volts, uint8_t f_carries, uint8_t f_breaks,
                                       uint8_t f_arc) {
    double across = relay_between(p, PIN_COM, pin);
    double now = closed ? across / RELAY_OHMS : 0;
    *amps += (now - *amps) / 400;
    if (*amps > max_amps && relay_first(r, f_carries))
        nh_fault(p, "%.1f A through the contact, which is made for %.0f A of direct current", *amps, max_amps);
    if (*broken > max_amps && relay_first(r, f_breaks))
        nh_fault(p, "it opens with %.1f A, and can break %.0f A of direct current", *broken, max_amps);
    if (!closed && *broken > RELAY_ARC_AMPS && across > max_volts && relay_first(r, f_arc))
        nh_fault(p, "it opens with %.1f A and then has %.1f V across: above %.0f V of direct voltage the arc may stay",
                 *broken, across, max_volts);
    *broken = 0;
}

static inline void relay_judge(nh_part *p, relay *r, double coil) {
    if (coil > RELAY_MOST && relay_first(r, RELAY_COIL))
        nh_fault(p, "%.1f V at the coil, which stands %.1f V", coil, (double)RELAY_MOST);
    relay_judge_contact(p, r, r->no, PIN_NO, &r->amps, &r->broken, (double)RELAY_AMPS, (double)RELAY_DC_VOLTS,
                        RELAY_CARRIES, RELAY_BREAKS, RELAY_ARC);
#ifdef PIN_NC
    relay_judge_contact(p, r, r->nc, PIN_NC, &r->nc_amps, &r->nc_broken, (double)RELAY_NC_AMPS,
                        (double)RELAY_NC_DC_VOLTS, RELAY_NC_CARRIES, RELAY_NC_BREAKS, RELAY_NC_ARC);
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
    relay *r = state;
    relay_contact(p, r, false, true);
    r->broken = 0;
    r->nc_broken = 0;
    nh_wake_at(p, nh_now(p) + RELAY_LOOK);
}

#define RELAY_MODEL(label)                                                                                             \
    { .name = label, .state_size = sizeof(relay), .power = relay_power, .wake = relay_wake }

#endif
