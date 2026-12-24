/* sink.h - what a device that wants more than 5 V says on the CC wire, for models of such chips.
 *
 * After the USB Power Delivery specification, revision 3.0, chapter 8: it waits for what the charger
 * offers, asks for one of it, and takes it when the charger says that it is ready. A charger that
 * says nothing in time stays a source of 5 V. It answers what it is asked and refuses the rest.
 *
 * The package is that of usbpd.h, and its model defines
 *
 *     sink_choose    the place of the offer to ask for, from 1, and the amperes
 *     sink_changed   s->phase is another one, or the offers are
 */
#ifndef USBPD_SINK_H
#define USBPD_SINK_H

#include "usbpd.h"

/* From the resistor of the charger at 5.1 kohm to ground (vRd-USB and more), 0.2 V at least. */
#define SINK_WIRE_VOLTS 0.2
/* The charger has made sure of the device before it gives 5 V; an estimate for the chip's own look. */
#define SINK_LOOK (20 * NH_MS)
#define SINK_AWAY (5 * NH_MS)
/* tSenderResponse, 24 to 30 ms, and tPSTransition, 450 to 550 ms. */
#define SINK_ANSWER (30 * NH_MS)
#define SINK_CHANGE (500 * NH_MS)

typedef enum sink_phase {
    SINK_ALONE,   /* nothing at CC */
    SINK_LISTENS, /* for the offers */
    SINK_ASKS,    /* for one of them */
    SINK_CHANGES, /* it has been accepted */
    SINK_HAS,     /* and is there */
    SINK_PLAIN,   /* 5 V of a source that does not speak */
} sink_phase;

typedef struct sink {
    usbpd line;
    uint8_t phase, count;
    uint8_t place, next; /* of the offer it has and the one it asks for; 0: 5 V as at first */
    bool refused;        /* the last request */
    double amps, next_amps;
    uint32_t offers[USBPD_OBJECTS];
    nh_time until; /* when patience ends in this phase */
    nh_time look;
} sink;

/* Return 0 to ask for nothing. */
static unsigned sink_choose(nh_part *p, void *state, const sink *s, double *amps);
static void sink_changed(nh_part *p, void *state);

static inline void sink_go(nh_part *p, void *state, sink *s, sink_phase phase, nh_time patience) {
    s->phase = phase;
    s->until = patience == NH_NEVER ? NH_NEVER : nh_now(p) + patience;
    sink_changed(p, state);
}

static inline double sink_volts(const sink *s) {
    return s->place ? usbpd_volts(s->offers[s->place - 1]) : 5;
}

/* The place of the highest fixed voltage up to `volts`, 0 if there is none, and all its amperes. */
static inline unsigned sink_highest(const sink *s, double volts, double *amps) {
    unsigned best = 0;
    for (unsigned i = 0; i < s->count; i++)
        if (usbpd_fixed(s->offers[i]) && usbpd_volts(s->offers[i]) <= volts + 0.01 &&
            (!best || usbpd_volts(s->offers[i]) > usbpd_volts(s->offers[best - 1])))
            best = i + 1;
    if (best)
        *amps = usbpd_amps(s->offers[best - 1]);
    return best;
}

static inline void sink_ask(nh_part *p, void *state, sink *s) {
    double amps = 0;
    unsigned place = sink_choose(p, state, s, &amps);
    if (!place || place > s->count)
        return;
    double most = usbpd_amps(s->offers[place - 1]);
    s->next = (uint8_t)place;
    s->next_amps = amps < most ? amps : most;
    uint32_t request = usbpd_request(place, s->next_amps, amps > most);
    usbpd_say(p, &s->line, USBPD_REQUEST, &request, 1);
    sink_go(p, state, s, SINK_ASKS, NH_NEVER);
}

static inline void sink_start(nh_part *p, void *state, sink *s, nh_time patience) {
    bool second = nh_volts(p, PIN_CC2) > nh_volts(p, PIN_CC1);
    usbpd_open(&s->line, false, second);
    s->count = s->place = s->next = 0;
    s->amps = 0;
    sink_go(p, state, s, SINK_LISTENS, patience);
}

static inline bool sink_wired(nh_part *p) {
    return nh_volts(p, PIN_CC1) > SINK_WIRE_VOLTS || nh_volts(p, PIN_CC2) > SINK_WIRE_VOLTS;
}

/* The charger must have it before it may answer, so a hard reset takes the power away, and that the
 * chip as well. */
static inline void sink_give_up(nh_part *p, void *state, sink *s) {
    nh_note(p, "the charger does not answer: hard reset");
    usbpd_hard_reset(p, &s->line);
    sink_go(p, state, s, SINK_LISTENS, NH_NEVER);
}

/* `patience`: how long it waits for offers before it takes the source for one of 5 V. */
static inline void sink_wake(nh_part *p, void *state, sink *s, nh_time patience) {
    nh_time now = nh_now(p);
    usbpd_wake(p, state, &s->line);
    if (now >= s->look && !s->line.sending) {
        bool wired = sink_wired(p);
        if (s->phase == SINK_ALONE && wired)
            sink_start(p, state, s, patience);
        /* What the wire says between two edges of a message can be anything. */
        if (s->phase != SINK_ALONE && !wired && now - s->line.edge > SINK_AWAY) {
            usbpd_close(p, &s->line);
            s->count = s->place = 0;
            sink_go(p, state, s, SINK_ALONE, NH_NEVER);
        }
        s->look = now + SINK_AWAY;
    }
    if (now < s->until)
        return;
    s->until = NH_NEVER;
    if (s->phase == SINK_LISTENS)
        sink_go(p, state, s, SINK_PLAIN, NH_NEVER);
    else if (s->phase == SINK_ASKS || s->phase == SINK_CHANGES)
        sink_give_up(p, state, s);
}

static inline nh_time sink_due(const sink *s) {
    nh_time t = usbpd_due(&s->line);
    if (!s->line.sending && s->look < t)
        t = s->look;
    return s->until < t ? s->until : t;
}

static inline void sink_power(nh_part *p, void *state, sink *s) {
    *s = (sink){.phase = SINK_ALONE, .until = NH_NEVER, .look = nh_now(p) + SINK_LOOK};
    sink_changed(p, state);
}

/* ------------------------------------------------- what comes over the wire */

static inline void sink_heard(nh_part *p, void *state, sink *s, unsigned kind, const uint32_t *objects,
                              unsigned count) {
    switch (kind) {
    case USBPD_SOURCE:
        s->count = (uint8_t)count;
        for (unsigned i = 0; i < count; i++)
            s->offers[i] = objects[i];
        sink_ask(p, state, s);
        if (s->phase != SINK_ASKS)
            sink_changed(p, state);
        break;
    case USBPD_ACCEPT:
        if (s->phase == SINK_ASKS)
            sink_go(p, state, s, SINK_CHANGES, SINK_CHANGE);
        break;
    case USBPD_REJECT:
        if (s->phase == SINK_ASKS) {
            s->refused = true;
            sink_go(p, state, s, s->place ? SINK_HAS : SINK_LISTENS, NH_NEVER);
        }
        break;
    case USBPD_READY:
        if (s->phase == SINK_CHANGES) {
            s->place = s->next;
            s->amps = s->next_amps;
            s->refused = false;
            sink_go(p, state, s, SINK_HAS, NH_NEVER);
        }
        break;
    case USBPD_SOFT_RESET:
        usbpd_say(p, &s->line, USBPD_ACCEPT, NULL, 0);
        sink_go(p, state, s, SINK_LISTENS, NH_NEVER);
        break;
    case USBPD_GET_SINK: {
        uint32_t least = usbpd_offer(5, 0.5);
        usbpd_say(p, &s->line, USBPD_SINK, &least, 1);
        break;
    }
    case USBPD_NOT_SUPPORTED:
        break;
    default:
        usbpd_say(p, &s->line, USBPD_NOT_SUPPORTED, NULL, 0);
    }
}

/* The time for an answer runs from the moment at which the question has got through. */
static inline void sink_sent(nh_part *p, sink *s, unsigned kind) {
    if (kind == USBPD_REQUEST && s->phase == SINK_ASKS)
        s->until = nh_now(p) + SINK_ANSWER;
}

static inline void sink_lost(nh_part *p, void *state, sink *s, unsigned kind) {
    if (kind == USBPD_REQUEST && s->phase == SINK_ASKS)
        sink_give_up(p, state, s);
}

/* The charger takes the voltage away and begins again. */
static inline void sink_reset(nh_part *p, void *state, sink *s) {
    s->count = s->place = 0;
    sink_go(p, state, s, SINK_LISTENS, NH_NEVER);
}

#endif
