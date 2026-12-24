/* Datagrams on one wire, as the TMC2208 and TMC2209 speak them (chapter 4 of their datasheets): the
 * first byte tells the rate, a CRC guards the rest, and an answer goes back on the same wire. The serial port of a
 * controller comes as whole characters, others as edges; who asked in one way gets the answer in the same. */
#ifndef TMC_WIRE_H
#define TMC_WIRE_H

#include "nh_model.h"

typedef struct wire {
    enum { IDLE, SYNC, BITS, GAP, WAIT, SEND, DEAF } state;
    uint8_t bytes[8];
    int count, bit;
    nh_time start, unit; /* of the byte; one bit */
    nh_time next;        /* the next moment at which something is due */
    int address;         /* which this chip answers to */
    int wait;            /* bits between a question and its answer */
    bool whole;          /* characters, not edges */
} wire;

/* The same bytes as swuart_calcCRC of the datasheet, chapter 4.2. */
static inline uint8_t wire_crc(const uint8_t *bytes, int count) {
    uint8_t crc = 0;
    for (int i = 0; i < count; i++)
        for (int bit = 0; bit < 8; bit++)
            crc = (uint8_t)(crc << 1) ^ ((crc >> 7 ^ bytes[i] >> bit) & 1 ? 7 : 0);
    return crc;
}

static uint32_t wire_read(nh_part *p, void *chip, uint8_t reg);
static void wire_write(nh_part *p, void *chip, uint8_t reg, uint32_t value);

/* The first byte ends in %0101: from its first fall to its third it is four bits. */
static inline void wire_edge(nh_part *p, wire *w, bool high) {
    nh_time now = nh_now(p);
    if (w->state == WAIT || w->state == SEND)
        return;
    if (w->state == DEAF) {
        w->next = now + 12 * w->unit;
        return;
    }
    if (high)
        return;
    if (w->state == GAP && now - w->start > 63 * w->unit)
        w->state = IDLE;
    if (w->state == SYNC && now - w->start > 4 * (NH_S / 9000))
        w->state = IDLE;
    if (w->state == IDLE) {
        w->state = SYNC;
        w->count = w->bit = 0;
        w->start = now;
    } else if (w->state == SYNC && !w->bit) {
        w->bit = 1;
    } else if (w->state == SYNC) {
        w->unit = (now - w->start) / 4;
        w->bytes[0] = 5;
        w->bit = 4;
        w->state = BITS;
        w->next = w->start + w->unit * 11 / 2;
    } else if (w->state == GAP) {
        w->bytes[w->count] = 0;
        w->bit = 0;
        w->state = BITS;
        w->start = now;
        w->next = now + w->unit * 3 / 2;
    }
}

static inline void wire_answer(nh_part *p, wire *w, void *chip) {
    uint8_t reg = w->bytes[2];
    uint32_t value = wire_read(p, chip, reg);
    w->bytes[0] = 5;
    w->bytes[1] = 0xff;
    w->bytes[2] = reg;
    for (int i = 0; i < 4; i++)
        w->bytes[3 + i] = (uint8_t)(value >> (24 - 8 * i));
    w->bytes[7] = wire_crc(w->bytes, 7);
    w->count = w->bit = 0;
    w->state = WAIT;
    w->next = nh_now(p) + (nh_time)w->wait * w->unit;
}

/* A byte is there: the last of a message, or one more to wait for. */
static inline nh_time wire_byte(nh_part *p, wire *w, bool high, void *chip) {
    nh_time now = nh_now(p);
    int whole = w->count >= 2 && w->bytes[1] != 0xff && !(w->bytes[2] & 0x80) ? 4 : 8;
    w->state = GAP;
    if (high && ++w->count < whole)
        return NH_NEVER;
    if (!high || wire_crc(w->bytes, whole - 1) != w->bytes[whole - 1]) {
        nh_note(p, high ? "a message with a wrong CRC is not taken" : "a byte without its stop bit is not taken");
        w->state = DEAF;
        return w->next = now + 12 * w->unit;
    }
    w->state = IDLE;
    if (w->bytes[1] != w->address)
        return NH_NEVER;
    if (whole == 4) {
        wire_answer(p, w, chip);
        return w->next;
    }
    uint32_t value = 0;
    for (int i = 0; i < 4; i++)
        value = value << 8 | w->bytes[3 + i];
    wire_write(p, chip, w->bytes[2] & 0x7f, value);
    return NH_NEVER;
}

/* A character of a controller's port, which says how long its bits are. */
static inline nh_time wire_heard(nh_part *p, wire *w, const nh_msg *m, void *chip) {
    nh_time now = nh_now(p);
    bool good = !(m->flags & (NH_BAD | NH_BREAK));
    if (w->state == WAIT || w->state == SEND)
        return w->next;
    if (w->state == GAP && now - w->start > 73 * w->unit)
        w->state = IDLE;
    w->unit = m->bit_ps;
    w->start = now;
    w->whole = true;
    if (w->state == DEAF)
        return w->next = now + 12 * w->unit;
    if (w->state != GAP) {
        w->count = 0;
        if (good && (nh_value(m) & 15) != 5) {
            nh_note(p, "a message that does not begin with 0x5 is not taken");
            w->state = DEAF;
            return w->next = now + 12 * w->unit;
        }
    }
    w->bytes[w->count] = (uint8_t)nh_value(m);
    return wire_byte(p, w, good, chip);
}

/* Does what is due and tells when to be called again. */
static inline nh_time wire_step(nh_part *p, wire *w, int pin, int port, void *chip) {
    nh_time now = nh_now(p);
    if (w->state == IDLE || w->state == SYNC || w->state == GAP)
        return NH_NEVER;
    if (now < w->next)
        return w->next;
    if (w->state == DEAF) {
        w->state = IDLE;
        return NH_NEVER;
    }
    if (w->state == WAIT)
        w->state = SEND;
    if (w->state == SEND) {
        if (w->count == 8) {
            nh_drive(p, pin, NH_Z);
            w->state = IDLE;
            w->whole = false;
            return NH_NEVER;
        }
        if (w->whole) {
            nh_msg m = nh_character(w->bytes[w->count++], (uint32_t)w->unit);
            nh_send(p, port, &m);
            return w->next = now + (w->count == 8 ? 14 : 10) * w->unit;
        }
        bool high = w->bit == 9 || (w->bit && w->bytes[w->count] >> (w->bit - 1) & 1);
        nh_drive(p, pin, high ? NH_HIGH : NH_LOW);
        w->next = now + w->unit;
        if (++w->bit == 10) {
            w->bit = 0;
            if (++w->count == 8)
                w->next += 4 * w->unit;
        }
        return w->next;
    }
    bool high = nh_level(p, pin);
    if (w->bit < 8) {
        w->bytes[w->count] |= (uint8_t)(high << w->bit);
        w->bit++;
        return w->next = w->start + w->unit * (nh_time)(2 * w->bit + 3) / 2;
    }
    return wire_byte(p, w, high, chip);
}

#endif
