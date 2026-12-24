/* The serial side of a chip full of registers: SPI in mode 0 or 3 with an address of seven
 * bits behind a bit that says "read", and I2C with the register in the first byte. */
#ifndef SERIAL_H
#define SERIAL_H

#include "nh_model.h"

typedef struct registers {
    /* What a register tells. Asked before it is known whether anybody takes it. */
    uint8_t (*read)(nh_part *p, void *state, int die, uint8_t reg);
    /* The byte has gone out: now flags are cleared. */
    void (*taken)(nh_part *p, void *state, int die, uint8_t reg);
    void (*write)(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte);
    /* Where a burst goes on. */
    uint8_t (*next)(void *state, int die, uint8_t reg);
} registers;

typedef struct serial {
    uint8_t in, out, bit, bytes, reg;
    bool selected, reads, pointed;
    nh_time edge_at;
} serial;

/* The wires of one die, and how it speaks. */
typedef struct wires {
    int die, sck, sdi, sdo;
    uint8_t skip;   /* bytes of nonsense before the first register */
    nh_time period; /* the shortest */
} wires;

static inline void serial_select(nh_part *p, serial *s, const wires *w, bool high) {
    if (high && s->selected && s->bit)
        nh_fault(p, "an SPI frame ends after %d bits of a byte", s->bit);
    s->selected = !high;
    s->bit = s->bytes = 0;
    s->edge_at = 0;
    nh_drive(p, w->sdo, NH_Z);
}

/* The bit before the next edge that takes one. */
static inline bool serial_give(nh_part *p, void *state, serial *s, const wires *w, const registers *r) {
    if (!s->bytes || !s->reads)
        return true;
    if (!s->bit)
        s->out = s->bytes <= w->skip ? 0xa5 : r->read(p, state, w->die, s->reg);
    return s->out >> (7 - s->bit) & 1;
}

static inline void serial_take(nh_part *p, void *state, serial *s, const wires *w, const registers *r, bool bit) {
    s->in = (uint8_t)(s->in << 1 | bit);
    s->bit = (s->bit + 1) & 7;
    if (s->bit)
        return;
    if (!s->bytes) {
        s->reads = s->in >> 7;
        s->reg = s->in & 0x7f;
    } else if (s->bytes > w->skip || !s->reads) {
        if (s->reads)
            r->taken(p, state, w->die, s->reg);
        else
            r->write(p, state, w->die, s->reg, s->in);
        s->reg = r->next(state, w->die, s->reg);
    }
    s->bytes = s->bytes < 255 ? s->bytes + 1 : 255;
}

/* The bits of a transfer that comes as a message, one by one. `bits` 0: it has just been selected, and how
 * the clock rests tells the two modes apart. */
static inline uint32_t serial_word(nh_part *p, void *state, serial *s, const wires *w, const registers *r, int port,
                                   uint32_t in, int bits) {
    if (!s->selected)
        return 1;
    if (bits)
        serial_take(p, state, s, w, r, in);
    else
        nh_listen(p, port, &(nh_msg){.bits = 1, .flags = nh_level(p, w->sck) ? NH_CPOL | NH_CPHA : 0});
    return serial_give(p, state, s, w, r);
}

static inline void serial_clock(nh_part *p, void *state, serial *s, const wires *w, const registers *r, bool high) {
    if (!s->selected)
        return;
    if (!high) {
        if (s->bytes && s->reads)
            nh_drive(p, w->sdo, serial_give(p, state, s, w, r) ? NH_HIGH : NH_LOW);
        return;
    }
    nh_time now = nh_now(p);
    if (s->edge_at && now - s->edge_at < w->period * 95 / 100)
        nh_fault(p, "SPI runs at %.1f MHz, at most %.1f MHz are allowed", (double)NH_US / (double)(now - s->edge_at),
                 (double)NH_US / (double)w->period);
    s->edge_at = now;
    serial_take(p, state, s, w, r, nh_level(p, w->sdi));
}

/* Block data update: once a byte of a word has been read, the other one stays what it was. */
typedef struct halves {
    uint8_t held[8], open;
} halves;

static inline uint8_t halves_read(const halves *h, int word, uint8_t now) {
    return h->open >> word & 1 ? h->held[word] : now;
}

static inline void halves_taken(halves *h, int word, bool wanted, uint8_t other) {
    bool second = h->open >> word & 1;
    if (!second && wanted)
        h->held[word] = other;
    h->open = (uint8_t)((h->open & ~(1 << word)) | (!second && wanted) << word);
}

static inline void serial_i2c_start(serial *s, bool read) {
    s->pointed = read;
}

static inline void serial_i2c_write(nh_part *p, void *state, serial *s, int die, const registers *r, uint8_t byte) {
    if (s->pointed) {
        r->write(p, state, die, s->reg, byte);
        s->reg = r->next(state, die, s->reg);
    } else {
        s->reg = byte;
    }
    s->pointed = true;
}

static inline uint8_t serial_i2c_read(nh_part *p, void *state, serial *s, int die, const registers *r) {
    uint8_t byte = r->read(p, state, die, s->reg);
    r->taken(p, state, die, s->reg);
    s->reg = r->next(state, die, s->reg);
    return byte;
}

#endif
