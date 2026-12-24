/* Messages of 40 bits over SPI, as the TMC2240 and the TMC5160 take them: a register and its value go in, a byte of
 * flags and the value of the message before come out. The runtime carries them bit by bit, or as edges. */
#ifndef TMC_SPI_H
#define TMC_SPI_H

#include "nh_model.h"

typedef struct chain {
    uint64_t shift, reply; /* 40 bits */
    int count;
    bool selected;
    nh_time clock_at, freed_at;
    nh_time rests, period; /* the shortest time high of CSN and the shortest period of SCK */
} chain;

static uint32_t chain_read(nh_part *p, void *chip, uint8_t reg);
static void chain_write(nh_part *p, void *chip, uint8_t reg, uint32_t value);
static uint8_t chain_flags(nh_part *p, void *chip);

static inline bool chain_out(const chain *s) {
    return s->shift >> 39 & 1;
}

/* What goes in comes out again 40 clocks later, for the next chip. */
static inline void chain_take(chain *s, bool bit) {
    s->shift = (s->shift << 1 | bit) & 0xffffffffffu;
    if (s->count < 40)
        s->count++;
}

static inline void chain_select(nh_part *p, chain *s, int out, void *chip, bool high) {
    nh_time now = nh_now(p);
    if (!high) {
        if (s->freed_at && now - s->freed_at < s->rests)
            nh_fault(p, "CSN was high for %.0f ns: it takes %.0f ns", (double)(now - s->freed_at) / NH_NS,
                     (double)s->rests / NH_NS);
        s->selected = true;
        s->shift = s->reply;
        s->count = 0;
        nh_drive(p, out, chain_out(s) ? NH_HIGH : NH_LOW);
        return;
    }
    nh_drive(p, out, NH_Z);
    if (!s->selected)
        return;
    s->selected = false;
    s->freed_at = now;
    if (!s->count)
        return;
    if (s->count < 40) {
        nh_fault(p, "SPI message of %d bits: they are 40 bits long, this one is ignored", s->count);
        return;
    }
    uint8_t first = (uint8_t)(s->shift >> 32), reg = first & 0x7f;
    uint32_t value = (uint32_t)s->shift;
    if (first & 0x80)
        chain_write(p, chip, reg, value);
    else
        value = chain_read(p, chip, reg);
    s->reply = (uint64_t)chain_flags(p, chip) << 32 | value;
}

static inline void chain_clock(nh_part *p, chain *s, int in, int out, bool high) {
    if (!s->selected)
        return;
    if (!high) {
        nh_drive(p, out, chain_out(s) ? NH_HIGH : NH_LOW);
        return;
    }
    if (s->clock_at && nh_now(p) - s->clock_at < s->period * 95 / 100)
        nh_fault(p, "SCK period of %.0f ns, at least %.0f ns are needed", (double)(nh_now(p) - s->clock_at) / NH_NS,
                 (double)s->period / NH_NS);
    s->clock_at = nh_now(p);
    chain_take(s, nh_level(p, in));
}

/* For the callback `spi`: the bits of a transfer that comes as a message, one by one. */
static inline uint32_t chain_bits(chain *s, uint32_t in, int count) {
    if (!s->selected)
        return 1;
    if (count)
        chain_take(s, in);
    return chain_out(s);
}

#endif
