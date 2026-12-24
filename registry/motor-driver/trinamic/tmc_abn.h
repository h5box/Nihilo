/* The counter for an encoder with A, B and N, as the TMC2240 and the TMC5160 have it. */
#ifndef TMC_ABN_H
#define TMC_ABN_H

#include "nh_model.h"

enum { ENCMODE = 0x38, X_ENC = 0x39, ENC_CONST = 0x3a, ENC_STATUS = 0x3b, ENC_LATCH = 0x3c };

typedef struct abn {
    uint32_t mode, factor, latch;
    int64_t position; /* in 1/65536 or 1/10000 */
    bool n_event, n_was;
    uint8_t ab;
} abn;

static inline uint32_t abn_shown(const abn *e) {
    if (e->mode >> 10 & 1)
        return (uint32_t)((e->position >= 0 ? e->position : e->position - 9999) / 10000);
    return (uint32_t)(e->position >> 16);
}

/* True if N has latched the count. */
static inline bool abn_edge(abn *e, bool a, bool b, bool n) {
    static const int8_t STEP[4][4] = {{0, 1, -1, 0}, {-1, 0, 0, 1}, {1, 0, 0, -1}, {0, -1, 1, 0}};
    uint8_t ab = (uint8_t)(b << 1 | a);
    int64_t whole = (int16_t)(e->factor >> 16), part = e->factor & 0xffff;
    e->position += STEP[e->ab][ab] * (e->mode >> 10 & 1 ? whole * 10000 + part : whole * 65536 + part);
    e->ab = ab;
    bool active = n == (e->mode >> 2 & 1);
    bool allowed = e->mode >> 3 & 1 || (a == (e->mode & 1) && b == (e->mode >> 1 & 1));
    uint32_t edges = e->mode >> 6 & 3;
    bool event = edges == 0 ? active : (edges & 1 && active && !e->n_was) || (edges & 2 && !active && e->n_was);
    e->n_was = active;
    if (!event || !allowed || !(e->mode & (1 << 4 | 1 << 5)))
        return false;
    e->latch = abn_shown(e);
    e->n_event = true;
    if (e->mode >> 8 & 1)
        e->position = 0;
    e->mode &= ~(1u << 5); /* clr_once has done its work */
    return true;
}

/* False: it is none of its registers. */
static inline bool abn_read(const abn *e, uint8_t reg, uint32_t *value) {
    if (reg < ENCMODE || reg > ENC_LATCH)
        return false;
    *value = reg == ENCMODE     ? e->mode
             : reg == X_ENC     ? abn_shown(e)
             : reg == ENC_CONST ? e->factor
             : reg == ENC_LATCH ? e->latch
                                : e->n_event;
    return true;
}

static inline bool abn_write(abn *e, uint8_t reg, uint32_t value) {
    switch (reg) {
    case ENCMODE:
        e->mode = value & 0x7ff;
        return true;
    case X_ENC:
        e->position = (int64_t)(int32_t)value * (e->mode >> 10 & 1 ? 10000 : 65536);
        return true;
    case ENC_CONST:
        e->factor = value;
        return true;
    case ENC_STATUS:
        e->n_event &= !(value & 1);
        return true;
    default:
        return false;
    }
}

#endif
