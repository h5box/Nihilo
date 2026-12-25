/* lora.h - frames of LoRa through nh_radio(), for models of whoever sends or hears them.
 *
 * A sender tells of a frame when its preamble begins, and says so again if it breaks off. Whoever hears keeps
 * what is in the air in a lora_ear and asks it for what it can follow. The numbers come from Semtech's
 * DS.SX1261-2.W.APP, revision 1.1.
 *
 * Not here: noise that spoils single symbols, so a frame is whole at its limit and not there 1 dB below;
 * reflections; and what one spreading factor does to another. */
#ifndef LORA_H
#define LORA_H

#include "nh_math.h"
#include "nh_model.h"

#include <math.h>
#include <stddef.h>
#include <string.h>

#define LORA_MARK 0x4c6f5261u
/* So much stronger a frame has to be than another one of its kind to be heard all the same, dB. An estimate:
 * the sheet has only numbers for a steady tone. */
#define LORA_CAPTURE 6
/* Symbols of the preamble that a receiver wants to hear. Estimate. */
#define LORA_LOCK 5
/* From one radio to the next on the same board, dB. Estimate. */
#define LORA_BESIDE 40

typedef struct lora_frame {
    uint32_t mark;
    bool broken_off; /* the frame that began at `begins` ends now */
    bool outside;    /* `dbm` is what arrives, and not what an antenna of this board sends */
    nh_time begins;
    double hertz, dbm;
    uint32_t bandwidth; /* Hz */
    uint8_t sf, cr;     /* 4/(4 + cr) */
    bool has_header, has_crc, inverted, slow;
    uint16_t sync, preamble;
    uint8_t size;
    uint8_t data[255];
} lora_frame;

static inline nh_time lora_symbol(const lora_frame *f) {
    return (nh_time)(ldexp(1e12, f->sf) / f->bandwidth + 0.5);
}
/* From the first symbol to the end of the header, and of the first 8 symbols, which every frame has. */
static inline nh_time lora_to_header(const lora_frame *f) {
    return (nh_time)((f->preamble + (f->sf < 7 ? 6.25 : 4.25) + 8) * (double)lora_symbol(f));
}
/* Page 41. */
static inline nh_time lora_length(const lora_frame *f) {
    int bits = 8 * f->size + (f->has_crc ? 16 : 0) - 4 * f->sf + (f->sf < 7 ? 0 : 8) + (f->has_header ? 20 : 0);
    int each = 4 * (f->sf - (f->slow ? 2 : 0));
    int blocks = bits > 0 ? (bits + each - 1) / each : 0;
    return lora_to_header(f) + (nh_time)(blocks * (f->cr + 4)) * lora_symbol(f);
}
static inline nh_time lora_ends(const lora_frame *f) {
    return f->begins + lora_length(f);
}

/* What still can be heard, dBm. Table 3-8: -124 at SF7 and -137 at SF12 with 125 kHz, and 10 dB less for ten
 * times the bandwidth. */
static inline double lora_limit(int sf, double bandwidth) {
    return -124 - (sf - 7) * 13 / 5.0 + 10 * nh_log10(bandwidth / 125e3);
}
/* kTB at 25 C and 6 dB of the receiver, which is an estimate. */
static inline double lora_noise(double bandwidth) {
    return -174 + 10 * nh_log10(bandwidth) + 6;
}
static inline double lora_rssi(const lora_frame *f, double loss) {
    return f->outside ? f->dbm : f->dbm - loss;
}

#define LORA_AT_ONCE 4
typedef struct lora_ear {
    lora_frame in[LORA_AT_ONCE];
    bool there[LORA_AT_ONCE], spoiled[LORA_AT_ONCE];
} lora_ear;

static inline bool lora_same_channel(const lora_frame *a, const lora_frame *b) {
    return a->sf == b->sf && a->bandwidth == b->bandwidth && fabs(a->hertz - b->hertz) < a->bandwidth / 2.0;
}
/* A packet of the runtime. -1: it is not of ours, or there is no room; else where it is. */
static inline int lora_comes(lora_ear *ear, nh_time now, const uint8_t *bytes, size_t length) {
    lora_frame f;
    if (length != sizeof f)
        return -1;
    memcpy(&f, bytes, sizeof f);
    if (f.mark != LORA_MARK || f.sf < 5 || f.sf > 12 || !f.bandwidth || f.cr > 4)
        return -1;
    int place = -1;
    for (int i = 0; i < LORA_AT_ONCE; i++) {
        if (ear->there[i] && lora_ends(&ear->in[i]) < now)
            ear->there[i] = false;
        if (ear->there[i] && f.broken_off && ear->in[i].begins == f.begins && ear->in[i].hertz == f.hertz) {
            ear->spoiled[i] = true;
            return -1;
        }
        if (!ear->there[i])
            place = i;
    }
    if (place < 0 || f.broken_off)
        return -1;
    ear->in[place] = f;
    ear->there[place] = true;
    ear->spoiled[place] = false;
    for (int i = 0; i < LORA_AT_ONCE; i++) {
        const lora_frame *o = &ear->in[i];
        if (i == place || !ear->there[i] || !lora_same_channel(o, &f))
            continue;
        double more = lora_rssi(&f, LORA_BESIDE) - lora_rssi(o, LORA_BESIDE);
        if (more > -LORA_CAPTURE)
            ear->spoiled[i] = true;
        if (more < LORA_CAPTURE)
            ear->spoiled[place] = true;
    }
    return place;
}

/* Whether a receiver that is set to `as` and has been awake since `since` can follow it. */
static inline bool lora_follows(const lora_frame *f, const lora_frame *as, nh_time since, double least) {
    int spare = f->preamble - LORA_LOCK;
    nh_time latest = f->begins + (nh_time)(spare > 0 ? spare : 0) * lora_symbol(f);
    return f->sf == as->sf && f->bandwidth == as->bandwidth && f->inverted == as->inverted && f->sync == as->sync &&
           fabs(f->hertz - as->hertz) <= 0.25 * f->bandwidth && since <= latest && lora_rssi(f, LORA_BESIDE) >= least;
}
/* The one it hears first, or -1. */
static inline int lora_find(const lora_ear *ear, const lora_frame *as, nh_time now, nh_time since, double least) {
    int best = -1;
    for (int i = 0; i < LORA_AT_ONCE; i++)
        if (ear->there[i] && lora_ends(&ear->in[i]) > now && lora_follows(&ear->in[i], as, since, least) &&
            (best < 0 || lora_rssi(&ear->in[i], LORA_BESIDE) > lora_rssi(&ear->in[best], LORA_BESIDE)))
            best = i;
    return best;
}

#endif
