/* usbpd.h - the CC wire of USB Power Delivery, bit by bit, for models of nh_model.h.
 *
 * After the USB Power Delivery specification, revision 3.0, chapters 5 and 6. Both ends of the cable
 * use it, so what one says has to get over the wire: 300 kbit/s with an edge at the start of every
 * bit and one in the middle of a 1, 64 bits to get in step, symbols of five bits, a CRC, and an
 * answer to every message that came whole. Without that answer it is said again.
 *
 * The part has pins CC1 and CC2 with `vih 0.65V vil 0.45V` and the elements
 *
 *     supply tx1 CC1 GND volts 0V ohms 1Gohm
 *     supply tx2 CC2 GND volts 0V ohms 1Gohm
 *
 * and its model defines
 *
 *     usbpd_heard    a message has come and is about to be confirmed
 *     usbpd_sent     the other end has confirmed the message
 *     usbpd_lost     it has not, and has been asked three times
 *     usbpd_reset    a hard reset has come
 *
 * It calls usbpd_open() with the wire that the cable has connected, hands on `edge`, calls
 * usbpd_wake() in every wake() and asks for the next one not later than usbpd_due().
 *
 * A chip that leaves the protocol to firmware sets `header`, which is then sent as it stands, reads
 * what came in `bytes`, and in usbpd_heard() may change `answer` or, with NH_NEVER in `answer_at`,
 * take it back.
 *
 * Left out: messages to the chip in the cable, long (extended) messages, and Fast Role Swap. */
#ifndef USBPD_H
#define USBPD_H

#include "nh_model.h"

enum {
    USBPD_GOOD_CRC = 1,
    USBPD_ACCEPT = 3,
    USBPD_REJECT = 4,
    USBPD_READY = 6,
    USBPD_GET_SOURCE = 7,
    USBPD_GET_SINK = 8,
    USBPD_SOFT_RESET = 13,
    USBPD_NOT_SUPPORTED = 16,
    /* With objects. */
    USBPD_DATA = 0x20,
    USBPD_SOURCE = USBPD_DATA | 1,
    USBPD_REQUEST = USBPD_DATA | 2,
    USBPD_SINK = USBPD_DATA | 4,
};

#define USBPD_OBJECTS 7
/* Header, objects and CRC. */
#define USBPD_BYTES (2 + 4 * USBPD_OBJECTS + 4)
/* Preamble, start, five bits for four, end. */
#define USBPD_BITS (64 + 20 + USBPD_BYTES * 10 + 5)

/* vSwing and zDriver, typical (table 5-4 of the specification: 1.05 to 1.2 V, 33 to 75 ohm). */
#define USBPD_VOLTS 1.125
#define USBPD_OHMS 50.0
#define USBPD_OFF_OHMS 1e9
/* tInterFrameGap is at least 25 us, the answer has to begin before 195 us (tTransmit). */
#define USBPD_ANSWER (50 * NH_US)
#define USBPD_GAP (100 * NH_US)
/* tReceive, 0.9 to 1.1 ms, and nRetryCount. */
#define USBPD_PATIENCE (1 * NH_MS)
#define USBPD_RETRIES 2

typedef struct usbpd {
    bool open, source; /* which end this is */
    uint8_t wire;      /* 0: CC1, 1: CC2 */

    /* What is being sent: an edge at `half` of a bit after `began`. */
    bool sending, high;
    uint16_t half, bits;
    nh_time began;
    uint8_t line[(USBPD_BITS + 7) / 8];

    /* What is being heard. */
    nh_time edge; /* the last one, or the end of the own message */
    bool middle;  /* the last edge was that in the middle of a 1 */
    bool inside;  /* after a start */
    uint32_t last;
    uint8_t bit, nibbles, bytes[USBPD_BYTES];

    /* The answer that is due, and the message that waits for one. */
    nh_time answer_at, say_at;
    uint16_t answer, header; /* `header`: of the firmware, 0 if the header is made here */
    bool waits;              /* it has been sent, and `say_at` is when patience ends */
    uint8_t kind, count, retries, id;
    int8_t other_id; /* of the last message heard, -1 at the start */
    uint32_t objects[USBPD_OBJECTS];
} usbpd;

static void usbpd_heard(nh_part *p, void *state, unsigned kind, const uint32_t *objects, unsigned count);
static void usbpd_sent(nh_part *p, void *state, unsigned kind);
static void usbpd_lost(nh_part *p, void *state, unsigned kind);
static void usbpd_reset(nh_part *p, void *state);

static const uint8_t USBPD_SYMBOLS[16] = {0x1e, 0x09, 0x14, 0x15, 0x0a, 0x0b, 0x0e, 0x0f,
                                          0x12, 0x13, 0x16, 0x17, 0x1a, 0x1b, 0x1c, 0x1d};
#define USBPD_FOUR(a, b, c, d) ((uint32_t)(a) | (uint32_t)(b) << 5 | (uint32_t)(c) << 10 | (uint32_t)(d) << 15)
#define USBPD_START USBPD_FOUR(0x18, 0x18, 0x18, 0x11)
#define USBPD_HARD_RESET USBPD_FOUR(0x07, 0x07, 0x07, 0x19)
#define USBPD_END 0x0d

static inline uint32_t usbpd_crc(const uint8_t *bytes, unsigned count) {
    uint32_t crc = 0xffffffff;
    for (unsigned i = 0; i < count; i++) {
        crc ^= bytes[i];
        for (int k = 0; k < 8; k++)
            crc = crc >> 1 ^ (crc & 1 ? 0xedb88320 : 0);
    }
    return ~crc;
}

/* A fixed supply, in steps of 50 mV and 10 mA, and the request for the one at `place`, from 1. */
static inline uint32_t usbpd_offer(double volts, double amps) {
    return (uint32_t)(volts * 20 + 0.5) << 10 | (uint32_t)(amps * 100 + 0.5);
}
static inline bool usbpd_fixed(uint32_t offer) {
    return offer >> 30 == 0;
}
static inline double usbpd_volts(uint32_t offer) {
    return (offer >> 10 & 0x3ff) / 20.0;
}
static inline double usbpd_amps(uint32_t offer) {
    return (offer & 0x3ff) / 100.0;
}
static inline uint32_t usbpd_request(unsigned place, double amps, bool too_little) {
    uint32_t steps = (uint32_t)(amps * 100 + 0.5);
    return place << 28 | (uint32_t)too_little << 26 | steps << 10 | steps;
}
static inline unsigned usbpd_place(uint32_t request) {
    return request >> 28 & 7;
}
static inline double usbpd_wanted(uint32_t request) {
    return (request >> 10 & 0x3ff) / 100.0;
}

/* ------------------------------------------------------------------- sending */

static inline void usbpd_hold(nh_part *p, const usbpd *l, double ohms, double volts) {
    nh_tune(p, l->wire ? ELEM_TX2_VOLTS : ELEM_TX1_VOLTS, volts);
    nh_tune(p, l->wire ? ELEM_TX2_OHMS : ELEM_TX1_OHMS, ohms);
}

static inline void usbpd_put(usbpd *l, uint32_t value, unsigned bits) {
    for (unsigned i = 0; i < bits; i++, l->bits++)
        if (value >> i & 1)
            l->line[l->bits / 8] |= (uint8_t)(1u << l->bits % 8);
}

static inline void usbpd_begin(nh_part *p, usbpd *l) {
    for (unsigned i = 0; i < sizeof l->line; i++)
        l->line[i] = 0;
    l->bits = 0;
    usbpd_put(l, 0xaaaaaaaa, 32);
    usbpd_put(l, 0xaaaaaaaa, 32);
    l->sending = true;
    l->high = l->inside = false;
    l->half = 0;
    l->began = nh_now(p) + NH_US;
    usbpd_hold(p, l, USBPD_OHMS, 0);
}

static inline void usbpd_frame(nh_part *p, usbpd *l, unsigned header, const uint32_t *objects) {
    uint8_t bytes[USBPD_BYTES] = {(uint8_t)header, (uint8_t)(header >> 8)};
    unsigned n = 2;
    for (unsigned i = 0; i < (header >> 12 & 7); i++)
        for (unsigned k = 0; k < 4; k++)
            bytes[n++] = (uint8_t)(objects[i] >> 8 * k);
    uint32_t crc = usbpd_crc(bytes, n);
    for (unsigned k = 0; k < 4; k++)
        bytes[n++] = (uint8_t)(crc >> 8 * k);
    usbpd_begin(p, l);
    usbpd_put(l, USBPD_START, 20);
    for (unsigned i = 0; i < n; i++) {
        usbpd_put(l, USBPD_SYMBOLS[bytes[i] & 15], 5);
        usbpd_put(l, USBPD_SYMBOLS[bytes[i] >> 4], 5);
    }
    usbpd_put(l, USBPD_END, 5);
}

/* Revision 3.0; the data role goes with the power role, as at first. */
static inline unsigned usbpd_header(const usbpd *l, unsigned kind, unsigned count, unsigned id) {
    return (kind & 0x1f) | (unsigned)l->source << 5 | 2u << 6 | (unsigned)l->source << 8 | id << 9 | count << 12;
}

/* Takes the place of a message that has not been confirmed yet. */
static inline void usbpd_say(nh_part *p, usbpd *l, unsigned kind, const uint32_t *objects, unsigned count) {
    l->kind = (uint8_t)kind;
    l->count = (uint8_t)count;
    for (unsigned i = 0; i < count; i++)
        l->objects[i] = objects[i];
    l->retries = USBPD_RETRIES;
    l->waits = false;
    if (kind == USBPD_SOFT_RESET)
        l->id = 0;
    l->say_at = nh_now(p) + USBPD_ANSWER + USBPD_GAP;
}

static inline void usbpd_hard_reset(nh_part *p, usbpd *l) {
    l->answer_at = l->say_at = NH_NEVER;
    l->id = 0;
    l->other_id = -1;
    usbpd_begin(p, l);
    usbpd_put(l, USBPD_HARD_RESET, 20);
}

/* When the edge at `half` is due. */
static inline nh_time usbpd_at(const usbpd *l, unsigned half) {
    return l->began + (nh_time)half * 5000000 / 3;
}

/* The next edge, or the end: the last bit gets an edge behind it, and the wire is low for a time
 * before it is let go (tHoldLowBMC). */
static inline void usbpd_step(nh_part *p, usbpd *l) {
    unsigned end = 2u * l->bits;
    if (l->half <= end || l->high) {
        l->high = !l->high;
        usbpd_hold(p, l, USBPD_OHMS, l->high ? USBPD_VOLTS : 0);
        bool one = l->half < end && l->half % 2 == 0 && l->line[l->half / 16] >> l->half / 2 % 8 & 1;
        l->half += l->half >= end || one || l->half % 2 ? 1 : 2;
        return;
    }
    l->sending = false;
    /* The wire was busy until now: that it is low says nothing yet about the other end. */
    l->edge = nh_now(p);
    usbpd_hold(p, l, USBPD_OFF_OHMS, 0);
}

/* ------------------------------------------------------------------- hearing */

static inline void usbpd_whole(nh_part *p, void *state, usbpd *l) {
    unsigned n = l->nibbles / 2, header = l->bytes[0] | (unsigned)l->bytes[1] << 8, count = header >> 12 & 7;
    if (l->nibbles % 2 || n != 6 + 4 * count)
        return;
    uint32_t crc = 0, objects[USBPD_OBJECTS] = {0};
    for (unsigned k = 0; k < 4; k++)
        crc |= (uint32_t)l->bytes[n - 4 + k] << 8 * k;
    if (crc != usbpd_crc(l->bytes, n - 4) || (header >> 8 & 1) == l->source)
        return;
    unsigned kind = (header & 0x1f) | (count ? USBPD_DATA : 0), id = header >> 9 & 7;
    if (kind == USBPD_GOOD_CRC) {
        if (!l->waits || id != l->id)
            return;
        l->waits = false;
        l->say_at = NH_NEVER;
        l->id = (l->id + 1) & 7;
        usbpd_sent(p, state, l->kind);
        return;
    }
    l->answer = (uint16_t)usbpd_header(l, USBPD_GOOD_CRC, 0, id);
    l->answer_at = nh_now(p) + USBPD_ANSWER;
    if (kind == USBPD_SOFT_RESET) {
        l->id = 0;
        l->other_id = -1;
    }
    if (l->other_id == (int)id)
        return;
    l->other_id = (int8_t)id;
    for (unsigned i = 0; i < count; i++)
        for (unsigned k = 0; k < 4; k++)
            objects[i] |= (uint32_t)l->bytes[2 + 4 * i + k] << 8 * k;
    usbpd_heard(p, state, kind, objects, count);
}

static inline void usbpd_bit(nh_part *p, void *state, usbpd *l, bool one) {
    l->last = l->last >> 1 | (uint32_t)one << 19;
    if (!l->inside) {
        if (l->last == USBPD_HARD_RESET) {
            l->last = 0;
            l->answer_at = l->say_at = NH_NEVER;
            l->id = 0;
            l->other_id = -1;
            usbpd_reset(p, state);
        } else if (l->last == USBPD_START) {
            l->inside = true;
            l->bit = l->nibbles = 0;
        }
        return;
    }
    if (++l->bit < 5)
        return;
    l->bit = 0;
    uint8_t symbol = l->last >> 15, value = 0;
    while (value < 16 && USBPD_SYMBOLS[value] != symbol)
        value++;
    if (value < 16 && l->nibbles < 2 * USBPD_BYTES) {
        uint8_t *byte = &l->bytes[l->nibbles / 2];
        *byte = l->nibbles % 2 ? (uint8_t)(*byte | value << 4) : value;
        l->nibbles++;
        return;
    }
    l->inside = false;
    if (symbol == USBPD_END)
        usbpd_whole(p, state, l);
}

/* A bit is 3.33 us. What is longer than one and a half is a pause. */
static inline void usbpd_edge(nh_part *p, void *state, usbpd *l, int pin) {
    if (!l->open || l->sending || pin != (l->wire ? PIN_CC2 : PIN_CC1))
        return;
    nh_time width = nh_now(p) - l->edge;
    l->edge = nh_now(p);
    if (width > 5 * NH_US) {
        l->middle = l->inside = false;
        l->last = 0;
    } else if (width >= 2500 * NH_NS) {
        l->middle = false;
        usbpd_bit(p, state, l, false);
    } else {
        l->middle = !l->middle;
        if (!l->middle)
            usbpd_bit(p, state, l, true);
    }
}

/* ---------------------------------------------------------------------- time */

static inline void usbpd_open(usbpd *l, bool source, unsigned wire) {
    *l = (usbpd){.open = true, .source = source, .wire = (uint8_t)wire, .other_id = -1};
    l->answer_at = l->say_at = NH_NEVER;
}

static inline void usbpd_close(nh_part *p, usbpd *l) {
    if (l->sending)
        usbpd_hold(p, l, USBPD_OFF_OHMS, 0);
    *l = (usbpd){0};
}

static inline nh_time usbpd_due(const usbpd *l) {
    if (!l->open)
        return NH_NEVER;
    if (l->sending)
        return usbpd_at(l, l->half);
    return l->answer_at < l->say_at ? l->answer_at : l->say_at;
}

static inline void usbpd_wake(nh_part *p, void *state, usbpd *l) {
    if (usbpd_due(l) > nh_now(p))
        return;
    if (l->sending) {
        usbpd_step(p, l);
        if (!l->sending && l->waits && l->answer_at == NH_NEVER)
            l->say_at = nh_now(p) + USBPD_PATIENCE;
        return;
    }
    if (l->answer_at <= nh_now(p)) {
        l->answer_at = NH_NEVER;
        usbpd_frame(p, l, l->answer, NULL);
        /* What is to be said comes behind it. */
        if (l->say_at != NH_NEVER)
            l->say_at = usbpd_at(l, 2u * l->bits) + USBPD_GAP;
        return;
    }
    if (l->waits && l->retries-- == 0) {
        l->waits = false;
        l->say_at = NH_NEVER;
        l->id = (l->id + 1) & 7;
        usbpd_lost(p, state, l->kind);
        return;
    }
    /* Not into what the other end is saying. */
    if (nh_now(p) - l->edge < 30 * NH_US) {
        l->say_at = nh_now(p) + USBPD_GAP;
        l->retries += l->waits;
        return;
    }
    l->waits = true;
    l->say_at = NH_NEVER;
    usbpd_frame(p, l, l->header ? l->header : usbpd_header(l, l->kind, l->count, l->id), l->objects);
}

#endif
