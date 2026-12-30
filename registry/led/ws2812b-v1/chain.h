/* A row of lamps of the family WS2812 behind one input, in one part: each keeps the first 24 bits that reach it after a
 * reset, passes on what follows, and shows what it has kept once the line has been low for long enough.
 *
 * Whoever includes this says before which pins are CHAIN_IN, CHAIN_OUT and CHAIN_SUPPLY, and has these parameters:
 * `lights`, `zero_least`, `zero_most`, `one_least`, `one_most` for the time that the line is high, `low_least` between
 * two bits, `pause` for the reset, `colour` for the current of one colour and `quiet` for that of a dark lamp. */
#ifndef WS2812_CHAIN_H
#define WS2812_CHAIN_H

#include "nh_model.h"

/* Of 64 lamps 19 us pass until a bit comes out, in which 16 others can follow it. */
enum { LIGHTS_MOST = 64, BITS = 24, WAITING = 32 };

/* What it takes at most until a bit comes out of a lamp: page 4 of the datasheet of 2016. */
#define DELAY (300 * NH_NS)
/* The table ends at 1 us or before. More than that is told once and does no harm until it is a reset. */
#define LONG_LOW NH_US

enum { ODD_PULSE = 1, SHORT_LOW = 2, LONG_GAP = 4, CUT_OFF = 8 };

typedef struct bit {
    nh_time begin;
    bool known, one; /* a single lamp begins to pass a bit on before it knows which one it is */
} bit;

typedef struct chain {
    uint32_t kept[LIGHTS_MOST], shown[LIGHTS_MOST]; /* green, red, blue */
    uint32_t bits;                                  /* since the last reset */
    nh_time rise, fall;                             /* the last edges */
    nh_time decides;                                /* on the bit that began at `rise` */
    bit out[WAITING];                               /* on their way to DO, the oldest at `first` */
    uint32_t first, last;
    bool high;      /* DO */
    bool receiving; /* since the last reset something has come */
    uint8_t said;
} chain;

static uint32_t chain_lights(nh_part *p) {
    return (uint32_t)nh_param(p, PARAM_LIGHTS);
}

static nh_time chain_time(nh_part *p, int param) {
    return (nh_time)(nh_param(p, param) * NH_S + 0.5);
}

/* A lamp makes its own pulses. How long they are is not published: a 0 in the middle of what the next one takes, a 1
 * close to the shortest, so that the low after it is long enough as well. */
static nh_time chain_out(nh_part *p, const chain *c) {
    if (c->first == c->last)
        return NH_NEVER;
    const bit *b = &c->out[c->first % WAITING];
    nh_time rises = b->begin + DELAY * chain_lights(p);
    if (!c->high)
        return rises;
    if (!b->known)
        return NH_NEVER;
    if (b->one)
        return rises + (9 * chain_time(p, PARAM_ONE_LEAST) + chain_time(p, PARAM_ONE_MOST)) / 10;
    return rises + (chain_time(p, PARAM_ZERO_LEAST) + chain_time(p, PARAM_ZERO_MOST)) / 2;
}

static nh_time chain_reset(nh_part *p, const chain *c) {
    return c->receiving && !nh_level(p, CHAIN_IN) ? c->fall + chain_time(p, PARAM_PAUSE) : NH_NEVER;
}

static void chain_plan(nh_part *p, const chain *c) {
    nh_time a = c->decides, b = chain_out(p, c), d = chain_reset(p, c);
    a = b < a ? b : a;
    nh_wake_at(p, d < a ? d : a);
}

static bool chain_first(chain *c, uint8_t what) {
    bool is = !(c->said & what);
    c->said |= what;
    return is;
}

static unsigned chain_ns(nh_time t) {
    return (unsigned)((t + NH_NS / 2) / NH_NS);
}

static void chain_draw(nh_part *p, const chain *c) {
    unsigned sum = 0, n = chain_lights(p);
    for (unsigned i = 0; i < n; i++)
        sum += (c->shown[i] >> 16 & 255) + (c->shown[i] >> 8 & 255) + (c->shown[i] & 255);
    nh_load(p, CHAIN_SUPPLY, n * nh_param(p, PARAM_QUIET) + nh_param(p, PARAM_COLOUR) * sum / 255);
}

static void chain_show(nh_part *p, chain *c) {
    uint32_t whole = c->bits / BITS, n = chain_lights(p);
    if (c->bits < n * BITS && c->bits % BITS && chain_first(c, CUT_OFF))
        nh_note(p, "the reset cut a colour off after %u of %d bits: that lamp stays as it was", c->bits % BITS, BITS);
    for (uint32_t i = 0; i < whole && i < n; i++)
        c->shown[i] = c->kept[i];
    c->bits = 0;
    c->receiving = false;
    chain_draw(p, c);
}

/* Where between a 0 and a 1 it decides is not published: in the middle between the longest 0 and the shortest 1. */
static void chain_decide(nh_part *p, chain *c) {
    bool one = nh_level(p, CHAIN_IN);
    c->decides = NH_NEVER;
    if (c->bits < chain_lights(p) * BITS) {
        uint32_t *kept = &c->kept[c->bits / BITS];
        *kept = *kept << 1 | one;
        c->bits++;
    } else {
        bit *b = &c->out[(c->last - 1) % WAITING];
        b->known = true;
        b->one = one;
    }
}

static void chain_wake(nh_part *p, void *state) {
    chain *c = state;
    nh_time now = nh_now(p);
    if (c->decides <= now)
        chain_decide(p, c);
    if (chain_out(p, c) <= now) {
        c->high = !c->high;
        nh_drive(p, CHAIN_OUT, c->high ? NH_HIGH : NH_LOW);
        if (!c->high)
            c->first++;
    }
    if (chain_reset(p, c) <= now)
        chain_show(p, c);
    chain_plan(p, c);
}

static void chain_rises(nh_part *p, chain *c) {
    nh_time now = nh_now(p), low = now - c->fall;
    if (c->receiving && low < chain_time(p, PARAM_LOW_LEAST) && chain_first(c, SHORT_LOW))
        nh_fault(p, "the data line is low for %u ns between two bits, it has to be for %u", chain_ns(low),
                 chain_ns(chain_time(p, PARAM_LOW_LEAST)));
    if (c->receiving && low > LONG_LOW && chain_first(c, LONG_GAP))
        nh_note(p,
                "the data line is low for %.1f us within a frame: longer than between bits, shorter than a reset of "
                "%.0f us",
                chain_ns(low) * 1e-3, nh_param(p, PARAM_PAUSE) * 1e6);
    /* A pulse on the heels of the last one: that one counts as it is now. */
    if (c->decides != NH_NEVER)
        chain_decide(p, c);
    c->rise = now;
    c->receiving = true;
    if (c->bits == chain_lights(p) * BITS)
        c->out[c->last++ % WAITING] = (bit){.begin = now};
    c->decides = now + (chain_time(p, PARAM_ZERO_MOST) + chain_time(p, PARAM_ONE_LEAST)) / 2;
}

static void chain_falls(nh_part *p, chain *c) {
    c->fall = nh_now(p);
    nh_time high = c->fall - c->rise;
    bool zero = high >= chain_time(p, PARAM_ZERO_LEAST) && high <= chain_time(p, PARAM_ZERO_MOST);
    bool one = high >= chain_time(p, PARAM_ONE_LEAST) && high <= chain_time(p, PARAM_ONE_MOST);
    if (c->receiving && !zero && !one && chain_first(c, ODD_PULSE))
        nh_fault(p, "the data line is high for %u ns: %u to %u is a 0, %u to %u a 1", chain_ns(high),
                 chain_ns(chain_time(p, PARAM_ZERO_LEAST)), chain_ns(chain_time(p, PARAM_ZERO_MOST)),
                 chain_ns(chain_time(p, PARAM_ONE_LEAST)), chain_ns(chain_time(p, PARAM_ONE_MOST)));
}

static void chain_edge(nh_part *p, void *state, int pin, bool high) {
    if (pin != CHAIN_IN)
        return;
    if (high)
        chain_rises(p, state);
    else
        chain_falls(p, state);
    chain_plan(p, state);
}

static void chain_power(nh_part *p, void *state, bool on) {
    chain *c = state;
    if (!on)
        return;
    c->decides = NH_NEVER;
    nh_drive(p, CHAIN_OUT, NH_LOW);
    chain_draw(p, c);
}

static void chain_frame(nh_part *p, const void *state, nh_frame *out) {
    const chain *c = state;
    out->width = (uint16_t)chain_lights(p);
    out->height = 1;
    out->rgb = true;
    for (unsigned i = 0; i < out->width; i++) {
        out->pixels[3 * i] = (uint8_t)(c->shown[i] >> 8);
        out->pixels[3 * i + 1] = (uint8_t)(c->shown[i] >> 16);
        out->pixels[3 * i + 2] = (uint8_t)c->shown[i];
    }
}

#define CHAIN_MODEL(NAME)                                                                                              \
    const nh_model NAME = {                                                                                            \
        .name = #NAME,                                                                                                 \
        .state_size = sizeof(chain),                                                                                   \
        .power = chain_power,                                                                                          \
        .wake = chain_wake,                                                                                            \
        .edge = chain_edge,                                                                                            \
        .frame = chain_frame,                                                                                          \
    }

#endif
