/* sensirion.h - the language of Sensirion's sensors on I2C, for models of nh_model.h.
 *
 * A master writes a command of 16 bits, behind which words of 16 bits may stand, each with
 * a CRC-8. An answer is words with a CRC-8 as well. A sensor that is busy acknowledges
 * nothing, and an answer is given once. The model defines two functions,
 *
 *     static int sensirion_words(nh_part *p, void *state, unsigned command) {..}
 *         how many words belong behind the command, SENSIRION_NO if there is no such one
 *     static void sensirion_command(nh_part *p, void *state, unsigned command,
 *                                   const uint16_t *word, int words) {..}
 *         does it: with the last acknowledge, or, if fewer words have come than belong
 *         there, when the transfer ends. `words` is -1 if a checksum was wrong
 *
 * answers with sensirion_clear() and sensirion_put() for each word, and hands on what the
 * bus brings as long as it is not busy:
 *
 *     .i2c_start  !busy && sensirion_start(p, state, &c->bus, read)
 *     .i2c_write  sensirion_write(p, state, &c->bus, byte)
 *     .i2c_read   sensirion_next(&c->bus)
 *     .i2c_stop   sensirion_stop(p, state, &c->bus)
 */
#ifndef SENSIRION_H
#define SENSIRION_H

#include "nh_model.h"

#define SENSIRION_NO (-1)
#define SENSIRION_LONGEST 4 /* words, of a command or an answer */

typedef struct sensirion {
    uint8_t in[2 + 3 * SENSIRION_LONGEST], out[3 * SENSIRION_LONGEST];
    uint8_t came, length, sent;
    int8_t words;       /* that belong behind the command */
    bool writing, done; /* a command comes, and has been carried out */
    bool answering;
} sensirion;

static int sensirion_words(nh_part *p, void *state, unsigned command);
static void sensirion_command(nh_part *p, void *state, unsigned command, const uint16_t *word, int words);

static inline uint8_t sensirion_crc(const uint8_t *b, int n) {
    unsigned crc = 0xff;
    for (int i = 0; i < 8 * n; i++) {
        if (i % 8 == 0)
            crc ^= b[i / 8];
        crc = crc & 0x80 ? (crc << 1 ^ 0x31) & 0xff : crc << 1;
    }
    return (uint8_t)crc;
}

static inline void sensirion_clear(sensirion *s) {
    s->length = s->sent = 0;
}
static inline void sensirion_put(sensirion *s, unsigned word) {
    if (s->length + 3 > (int)sizeof s->out)
        return;
    uint8_t *b = s->out + s->length;
    b[0] = (uint8_t)(word >> 8);
    b[1] = (uint8_t)word;
    b[2] = sensirion_crc(b, 2);
    s->length += 3;
}

static inline void sensirion_run(nh_part *p, void *state, sensirion *s, bool sound) {
    uint16_t word[SENSIRION_LONGEST] = {0};
    int words = (s->came - 2) / 3;
    for (int i = 0; i < words; i++)
        word[i] = (uint16_t)(s->in[2 + 3 * i] << 8 | s->in[3 + 3 * i]);
    s->done = true;
    sensirion_command(p, state, (unsigned)s->in[0] << 8 | s->in[1], word, sound ? words : -1);
}

/* The end of a transfer, by a stop or by the start of the next one. */
static inline void sensirion_stop(nh_part *p, void *state, sensirion *s) {
    if (s->writing && !s->done && s->came >= 2)
        sensirion_run(p, state, s, true);
    if (s->answering)
        sensirion_clear(s);
    s->writing = s->answering = false;
}

/* False if there is nothing to read. */
static inline bool sensirion_start(nh_part *p, void *state, sensirion *s, bool read) {
    sensirion_stop(p, state, s);
    if (read) {
        s->answering = s->length > 0;
        return s->answering;
    }
    s->writing = true;
    s->done = false;
    s->came = 0;
    return true;
}

static inline bool sensirion_write(nh_part *p, void *state, sensirion *s, uint8_t byte) {
    if (!s->writing || s->done || s->came >= (int)sizeof s->in)
        return false;
    s->in[s->came++] = byte;
    if (s->came < 2)
        return true;
    if (s->came == 2) {
        s->words = (int8_t)sensirion_words(p, state, (unsigned)s->in[0] << 8 | byte);
        if (s->words == SENSIRION_NO) {
            s->done = true;
            nh_note(p, "command 0x%02x%02x is not in the datasheet", s->in[0], byte);
            return false;
        }
    } else if ((s->came - 2) % 3 == 0 && sensirion_crc(s->in + s->came - 3, 2) != byte) {
        nh_note(p, "command 0x%02x%02x came with a wrong checksum", s->in[0], s->in[1]);
        sensirion_run(p, state, s, false);
        return false;
    }
    if (s->came == 2 + 3 * s->words)
        sensirion_run(p, state, s, true);
    return true;
}

/* Behind the answer the bus stays high. */
static inline uint8_t sensirion_next(sensirion *s) {
    return s->sent < s->length ? s->out[s->sent++] : 0xff;
}

/* The numbers in which temperature and humidity are sent; `scale` is 65535 or 65536. */
static inline unsigned sensirion_ticks(double part, double scale) {
    double ticks = part * scale + 0.5;
    return ticks > 0 ? (ticks < 65535 ? (unsigned)ticks : 65535) : 0;
}
static inline unsigned sensirion_celsius(double celsius, double scale) {
    return sensirion_ticks((celsius + 45) / 175, scale);
}

/* A knob, whatever somebody has set it to. */
static inline double sensirion_knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

#endif
