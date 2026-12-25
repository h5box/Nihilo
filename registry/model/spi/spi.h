/* spi.h - a target on SPI, for models of nh_model.h.
 *
 * A controller of a chip sends whole words, see `spi` in nh_model.h. Firmware that moves the
 * pins itself makes edges, and of those the runtime tells no words. With this file a model does
 * not have to care: whoever has the clock, it is asked the same question. Its package says
 * `use model/spi`, and it defines
 *
 *     static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits)
 *         with bits 0 when CS has gone low, else `in` is a word of 8 bits that has come.
 *         Returns what goes out during the next one, SPI_SILENT for nothing.
 *     static void spi_over(nh_part *p, void *state, bool whole)
 *         CS has gone high; `whole` if that was not within a word.
 *
 * has a spi_wire in its state, and hands on:
 *
 *     .spi    return spi_asked(p, state, &c->wire, port, in, bits);
 *     .edge   spi_edge(p, state, &c->wire, pin, high);
 *
 * Pins are SPI_SCK, SPI_MOSI, SPI_MISO and SPI_CS, unless defined otherwise PIN_SCK and so on;
 * without a data input SPI_MOSI is -1. SPI_CPHA is 1 if bits are taken at the second edge of
 * the clock. SPI_CPOL is the level at which it rests; an expression with `p` for a chip that
 * looks when CS goes low, and with SPI_CPHA `w->rests` one that takes bits at the rising edge of either. */
#ifndef SPI_H
#define SPI_H

#include "nh_model.h"

#ifndef SPI_SCK
#define SPI_SCK PIN_SCK
#endif
#ifndef SPI_MOSI
#define SPI_MOSI PIN_MOSI
#endif
#ifndef SPI_MISO
#define SPI_MISO PIN_MISO
#endif
#ifndef SPI_CS
#define SPI_CS PIN_CS
#endif
#ifndef SPI_CPHA
#define SPI_CPHA 0
#endif
#ifndef SPI_CPOL
#define SPI_CPOL 0
#endif

/* Leaves the wire alone. */
#define SPI_SILENT 0x100u

typedef struct spi_wire {
    uint32_t in, out;
    uint8_t got;   /* bits of the word that have come */
    bool selected; /* CS is low, and the model knows */
    bool rests;    /* the level of the clock when CS went low */
} spi_wire;

static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits);
static void spi_over(nh_part *p, void *state, bool whole);

static inline void spi_show(nh_part *p, const spi_wire *w, int bit) {
    if (w->out & SPI_SILENT)
        nh_drive(p, SPI_MISO, NH_Z);
    else
        nh_drive(p, SPI_MISO, w->out >> (7 - bit) & 1 ? NH_HIGH : NH_LOW);
}

/* The runtime and the edge of CS both say so, and which of them comes first is not said. */
static inline void spi_select(nh_part *p, void *state, spi_wire *w, int port) {
    if (w->selected)
        return;
    w->selected = true;
    w->got = 0;
    w->in = 0;
    w->rests = SPI_CPOL;
    nh_listen(p, port, &(nh_msg){.bits = 8, .flags = (SPI_CPHA ? NH_CPHA : 0) | (w->rests ? NH_CPOL : 0)});
    w->out = spi_word(p, state, 0, 0);
    if (!SPI_CPHA)
        spi_show(p, w, 0);
}

static inline uint32_t spi_asked(nh_part *p, void *state, spi_wire *w, int port, uint32_t in, int bits) {
    if (bits)
        w->out = spi_word(p, state, in, bits);
    else
        spi_select(p, state, w, port);
    return w->out & SPI_SILENT ? 0xff : w->out;
}

static inline void spi_edge(nh_part *p, void *state, spi_wire *w, int pin, bool high) {
    if (pin == SPI_CS && !high) {
        spi_select(p, state, w, PORT_SPI);
    } else if (pin == SPI_CS && w->selected) {
        w->selected = false;
        nh_drive(p, SPI_MISO, NH_Z);
        spi_over(p, state, w->got == 0);
    }
    if (pin != SPI_SCK || !w->selected)
        return;
    if ((high != w->rests) == !SPI_CPHA) {
        w->in = w->in << 1 | (SPI_MOSI >= 0 && nh_level(p, SPI_MOSI));
        if (++w->got < 8)
            return;
        w->got = 0;
        w->out = spi_word(p, state, w->in & 0xff, 8);
        w->in = 0;
    } else {
        spi_show(p, w, w->got);
    }
}

#endif
