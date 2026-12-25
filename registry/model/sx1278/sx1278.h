/* sx1278.h - Semtech's SX1278 in LoRa mode, after the datasheet SX1276/77/78/79, revision 4, March 2015.
 *
 * A module includes it, after it has said which pins the chip's are if those have other names (SI_NRESET,
 * SI_DIO0 to SI_DIO5, SPI_CS and the others of spi.h), and defines
 *
 *     SI_SUPPLY   the pin that feeds it
 *     SI_PA_HP    1 if the antenna is at PA_BOOST, 0 if it is at RFO_LF
 *
 * and ends with SX1278_MODEL(symbol).
 *
 * What the model does not know it says with a fault: FSK and OOK, hopping, the endless frame for analyzers.
 * Silent: the clock at DIO5 and the wideband RSSI, which read 0; the gain that somebody sets by hand; that the
 * chip may send with +20 dBm only 1 % of the time; and what Semtech's list of errata says. */
#ifndef SX1278_H
#define SX1278_H

#ifndef SPI_CS
#define SPI_CS PIN_NSS
#endif
#ifndef SI_NRESET
#define SI_NRESET PIN_NRESET
#endif
#ifndef SI_DIO0
#define SI_DIO0 PIN_DIO0
#define SI_DIO1 PIN_DIO1
#define SI_DIO2 PIN_DIO2
#define SI_DIO3 PIN_DIO3
#define SI_DIO4 PIN_DIO4
#define SI_DIO5 PIN_DIO5
#endif

#include "model/lora/lora.h"
#include "model/spi/spi.h"
#include "nh_math.h"

enum { SI_SLEEP, SI_STANDBY, SI_FSTX, SI_TX, SI_FSRX, SI_RX, SI_RX_ONCE, SI_CAD };
enum {
    SI_CAD_DETECTED = 1,
    SI_CAD_DONE = 4,
    SI_TX_DONE = 8,
    SI_VALID_HEADER = 0x10,
    SI_CRC_ERROR = 0x20,
    SI_RX_DONE = 0x40,
    SI_RX_TIMEOUT = 0x80,
};
enum {
    SI_FIFO = 0x00,
    SI_OP_MODE = 0x01,
    SI_FRF = 0x06,
    SI_PA_CONFIG = 0x09,
    SI_PA_RAMP = 0x0a,
    SI_OCP = 0x0b,
    SI_FIFO_AT = 0x0d,
    SI_TX_BASE = 0x0e,
    SI_RX_BASE = 0x0f,
    SI_RX_CURRENT = 0x10,
    SI_IRQ_MASK = 0x11,
    SI_IRQ = 0x12,
    SI_RX_BYTES = 0x13,
    SI_HEADERS = 0x14,
    SI_PACKETS = 0x16,
    SI_MODEM_STAT = 0x18,
    SI_SNR = 0x19,
    SI_PACKET_RSSI = 0x1a,
    SI_RSSI = 0x1b,
    SI_HOP_CHANNEL = 0x1c,
    SI_MODEM_1 = 0x1d,
    SI_MODEM_2 = 0x1e,
    SI_SYMBOLS = 0x1f,
    SI_PREAMBLE = 0x20,
    SI_LENGTH = 0x22,
    SI_MOST = 0x23,
    SI_HOPS = 0x24,
    SI_RX_BYTE_AT = 0x25,
    SI_MODEM_3 = 0x26,
    SI_FEI = 0x28,
    SI_OPTIMIZE = 0x31,
    SI_INVERT = 0x33,
    SI_THRESHOLD = 0x37,
    SI_SYNC = 0x39,
    SI_MAPPING = 0x40,
    SI_PA_DAC = 0x4d,
};

typedef struct si_chip {
    spi_wire wire;
    uint8_t got;     /* 0: the next byte is an address */
    uint8_t address; /* with bit 7 for writing */
    bool deaf;       /* this transfer began before the chip was there */
    uint8_t mode;
    bool lora, shared;
    uint8_t reg[128]; /* with the LoRa page from 0x0d to 0x3f */
    uint8_t buffer[256];
    uint8_t rx_next;
    nh_time low;   /* NRESET fell */
    nh_time ready; /* after a reset; before that nobody may talk to it */
    nh_time busy;  /* the mode that was asked for is not reached yet */
    nh_time since; /* the receiver is awake */
    nh_time ends, header, window;
    bool processing; /* the second half of a detection */
    bool heard;      /* what the first half has found */
    lora_ear ear;
    int8_t follows;
    bool on_air;
    lora_frame sent;
} si_chip;

static const uint32_t SI_BANDWIDTH[10] = {7800, 10400, 15600, 20800, 31250, 41700, 62500, 125000, 250000, 500000};

static uint32_t si_number(const uint8_t *b, int n) {
    uint32_t v = 0;
    while (n--)
        v = v << 8 | *b++;
    return v;
}
static int si_sf(const si_chip *c) {
    return c->reg[SI_MODEM_2] >> 4;
}
/* Settings that do not exist are refused where it starts; until then any number does. */
static int si_width(const si_chip *c) {
    int at = c->reg[SI_MODEM_1] >> 4;
    return at > 9 ? 9 : at;
}
static uint32_t si_bandwidth(const si_chip *c) {
    return SI_BANDWIDTH[si_width(c)];
}
static int si_row(const si_chip *c) {
    int sf = si_sf(c);
    return sf < 6 ? 0 : sf > 12 ? 6 : sf - 6;
}
/* 32 MHz / 2^19 for each step. */
static double si_hertz(const si_chip *c) {
    return si_number(c->reg + SI_FRF, 3) * 32e6 / 524288;
}
static nh_time si_symbol(const si_chip *c) {
    return (nh_time)(ldexp(1e12, si_sf(c)) / si_bandwidth(c) + 0.5);
}

/* The column "reset" of section 6.4. Where table 41 has other numbers those belong to the FSK page. */
static void si_defaults(si_chip *c) {
    static const uint8_t RESET[][2] = {
        {0x06, 0x6c}, {0x07, 0x80}, {0x09, 0x4f}, {0x0a, 0x09}, {0x0b, 0x2b}, {0x0c, 0x20}, {0x0e, 0x80},
        {0x1d, 0x72}, {0x1e, 0x70}, {0x1f, 0x64}, {0x21, 0x08}, {0x22, 0x01}, {0x23, 0xff}, {0x31, 0xc3},
        {0x33, 0x27}, {0x37, 0x0a}, {0x39, 0x12}, {0x42, 0x12}, {0x44, 0x2d}, {0x4b, 0x09}, {0x4d, 0x84},
        {0x61, 0x13}, {0x62, 0x0e}, {0x63, 0x5b}, {0x64, 0xdb}, {0x70, 0xd0},
    };
    memset(c->reg, 0, sizeof c->reg);
    for (size_t i = 0; i < sizeof RESET / sizeof *RESET; i++)
        c->reg[RESET[i][0]] = RESET[i][1];
    c->reg[SI_OP_MODE] = 8;
}

/* ------------------------------------------------------------------ pins and power */

static bool si_listens(const si_chip *c) {
    return c->mode == SI_RX || c->mode == SI_RX_ONCE;
}
/* Table 18. */
static bool si_dio(const si_chip *c, int n) {
    int to = c->reg[SI_MAPPING + n / 4] >> (6 - 2 * (n % 4)) & 3;
    uint8_t irq = c->reg[SI_IRQ];
    bool locked = c->mode >= SI_FSTX && c->busy == NH_NEVER;
    static const uint8_t FLAG[4][3] = {
        {SI_RX_DONE, SI_TX_DONE, SI_CAD_DONE},
        {SI_RX_TIMEOUT, 0, SI_CAD_DETECTED},
        {0, 0, 0},
        {SI_CAD_DONE, SI_VALID_HEADER, SI_CRC_ERROR},
    };
    if (!c->lora || to == 3)
        return false;
    if (n == 5)
        return to == 0 && c->busy == NH_NEVER;
    if (n == 4)
        return to == 0 ? irq & SI_CAD_DETECTED : locked;
    return irq & FLAG[n][to];
}
static void si_show(nh_part *p, const si_chip *c) {
    static const int PINS[6] = {SI_DIO0, SI_DIO1, SI_DIO2, SI_DIO3, SI_DIO4, SI_DIO5};
    bool there = c->ready == NH_NEVER && c->low == NH_NEVER;
    for (int i = 0; i < 6; i++)
        nh_drive(p, PINS[i], !there ? NH_Z : si_dio(c, i) ? NH_HIGH : NH_LOW);
}

/* Section 5.4.2 and table 34. */
static double si_dbm(const si_chip *c) {
    uint8_t pa = c->reg[SI_PA_CONFIG];
    if (pa & 0x80)
        return 2 + (pa & 15) + ((c->reg[SI_PA_DAC] & 7) == 7 ? 3 : 0);
    return 10.8 + 0.6 * (pa >> 4 & 7) - 15 + (pa & 15);
}
/* Table 6: straight between its lines, and for PA_BOOST below +17 dBm no less than there. */
static double si_sending(const si_chip *c) {
    double dbm = si_dbm(c);
    if (c->reg[SI_PA_CONFIG] & 0x80)
        return 87e-3 + fmax(dbm - 17, 0) / 3 * 33e-3;
    return 20e-3 + fmax(dbm - 7, 0) / 6 * 9e-3;
}
/* Table 37. */
static double si_limit(const si_chip *c) {
    int trim = c->reg[SI_OCP] & 31;
    return !(c->reg[SI_OCP] & 32) ? 1 : (trim <= 15 ? 45 + 5 * trim : trim <= 27 ? 10 * trim - 30 : 240) * 1e-3;
}
/* Tables 6, 10 and 17, bands 2 and 3. */
static void si_draw(nh_part *p, const si_chip *c) {
    uint32_t bw = si_bandwidth(c);
    double receiver = bw <= 62500 ? 11e-3 : bw == 125000 ? 11.5e-3 : bw == 250000 ? 12.4e-3 : 13.8e-3;
    double thinking = bw < 62500 ? 5.2e-3 : bw == 62500 ? 5.6e-3 : bw == 125000 ? 6e-3 : bw == 250000 ? 6.8e-3 : 8.3e-3;
    double amps = 1.6e-3;
    if (c->ready != NH_NEVER || c->mode == SI_STANDBY)
        amps = 1.6e-3;
    else if (c->mode == SI_SLEEP)
        amps = 0.2e-6;
    else if (c->busy != NH_NEVER || c->mode == SI_FSTX || c->mode == SI_FSRX || !c->lora)
        amps = 5.8e-3;
    else if (c->mode == SI_TX)
        amps = si_sending(c);
    else
        amps = c->processing ? thinking : receiver;
    /* Page 116: up to 1 mA more while NRESET is held. */
    nh_load(p, SI_SUPPLY, amps + (c->low != NH_NEVER ? 1e-3 : 0));
}
static void si_tell(nh_part *p, si_chip *c) {
    si_show(p, c);
    si_draw(p, c);
    nh_time first = c->ready;
    const nh_time all[] = {c->busy, c->ends, c->header, c->window};
    for (int i = 0; i < 4; i++)
        first = all[i] < first ? all[i] : first;
    nh_wake_at(p, first);
}
static void si_raise(si_chip *c, uint8_t what) {
    c->reg[SI_IRQ] |= what & (uint8_t)~c->reg[SI_IRQ_MASK];
}

/* ------------------------------------------------------------------ modes */

static void si_forget(si_chip *c) {
    c->ends = c->header = c->window = NH_NEVER;
    c->follows = -1;
    c->processing = false;
}
/* 0, or the first thing that keeps it from sending or hearing. */
static const char *si_missing(const si_chip *c) {
    double hertz = si_hertz(c);
    int sf = si_sf(c);
    uint8_t cr = c->reg[SI_MODEM_1] >> 1 & 7;
    if (!c->lora)
        return "the model knows LoRa only, and LongRangeMode is off";
    if (!((hertz >= 137e6 && hertz <= 175e6) || (hertz >= 410e6 && hertz <= 525e6)))
        return "this frequency is in none of the bands of an SX1278";
    if (sf < 6 || sf > 12 || c->reg[SI_MODEM_1] >> 4 > 9 || cr < 1 || cr > 4)
        return "a spreading factor, bandwidth or coding rate that does not exist";
    if (hertz < 200e6 && si_bandwidth(c) > 125000)
        return "in the band at 169 MHz there are no 250 and 500 kHz";
    if (sf == 6 && !(c->reg[SI_MODEM_1] & 1))
        return "SF6 works without a header only";
    if ((c->reg[SI_OPTIMIZE] & 7) != (sf == 6 ? 5 : 3) || c->reg[SI_THRESHOLD] != (sf == 6 ? 0x0c : 0x0a))
        return "RegDetectOptimize or RegDetectionThreshold is not for this spreading factor";
    if (c->reg[SI_HOPS])
        return "the model does not hop";
    if (!c->reg[SI_LENGTH])
        return "a PayloadLength of 0 is not permitted";
    return 0;
}
/* Page 56, and table 7. The 5 us and 1.25 times the ramp are the formula for FSK. What a LoRa receiver needs
 * after its synthesizer has locked is not said: as long again, an estimate. */
static double si_takes(const si_chip *c, int from, int to) {
    static const uint16_t RAMP[16] = {3400, 2000, 1000, 500, 250, 125, 100, 62, 50, 40, 31, 25, 20, 15, 12, 10};
    double us = from == SI_SLEEP && to != SI_SLEEP ? 250 : 0;
    if (to >= SI_FSTX && !((from == SI_FSTX && to == SI_TX) || (from == SI_FSRX && to >= SI_RX)))
        us += 60;
    if (to == SI_TX)
        us += 5 + 1.25 * RAMP[c->reg[SI_PA_RAMP] & 15];
    if (to >= SI_RX)
        us += 60;
    return us;
}
static void si_enter(nh_part *p, si_chip *c, int mode) {
    if (c->on_air) {
        c->sent.broken_off = true;
        nh_radio(p, &c->sent, sizeof c->sent);
        c->on_air = false;
    }
    si_forget(c);
    const char *missing = mode == SI_TX || mode >= SI_RX ? si_missing(c) : 0;
    double us = si_takes(c, c->mode, mode);
    c->mode = (uint8_t)mode;
    c->reg[SI_OP_MODE] = (uint8_t)((c->reg[SI_OP_MODE] & 0x78) | (c->lora ? 0x80 : 0) | mode);
    c->since = NH_NEVER;
    c->busy = us > 0 ? nh_now(p) + (nh_time)(us * (double)NH_US) : NH_NEVER;
    if (mode == SI_SLEEP) {
        memset(c->buffer, 0, sizeof c->buffer);
        memset(c->reg + SI_HEADERS, 0, 4);
    }
    if (mode == SI_RX || mode == SI_RX_ONCE) {
        memset(c->reg + SI_HEADERS, 0, 4);
        c->rx_next = c->reg[SI_RX_BYTE_AT] = c->reg[SI_RX_BASE];
    }
    if (missing) {
        nh_fault(p, "%s", missing);
        c->reg[SI_HOP_CHANNEL] |= 0x80;
        c->busy = NH_NEVER;
    } else if (mode >= SI_FSTX) {
        c->reg[SI_HOP_CHANNEL] &= 0x7f;
    }
}
static void si_reset(nh_part *p, si_chip *c, double seconds) {
    si_enter(p, c, SI_STANDBY);
    c->lora = c->shared = false;
    si_defaults(c);
    memset(c->buffer, 0, sizeof c->buffer);
    c->mode = SI_STANDBY;
    c->reg[SI_OP_MODE] = 8 | SI_STANDBY;
    c->busy = NH_NEVER;
    c->ready = nh_now(p) + (nh_time)(seconds * (double)NH_S);
}

/* ------------------------------------------------------------------ frames */

static lora_frame si_as(const si_chip *c) {
    lora_frame f;
    memset(&f, 0, sizeof f); /* the gaps, too: they go over the air */
    uint8_t sync = c->reg[SI_SYNC];
    f.mark = LORA_MARK;
    f.hertz = si_hertz(c);
    f.sf = (uint8_t)si_sf(c);
    f.bandwidth = si_bandwidth(c);
    f.cr = c->reg[SI_MODEM_1] >> 1 & 7;
    f.slow = c->reg[SI_MODEM_3] >> 3 & 1;
    f.has_header = !(c->reg[SI_MODEM_1] & 1);
    f.has_crc = c->reg[SI_MODEM_2] >> 2 & 1;
    f.inverted = c->reg[SI_INVERT] >> 6 & 1;
    f.preamble = (uint16_t)si_number(c->reg + SI_PREAMBLE, 2);
    f.size = c->reg[SI_LENGTH];
    /* 0x12 here is 0x1424 of the newer chips and 0x34 is 0x3444, the two words that both sheets have. */
    f.sync = (uint16_t)((sync & 0xf0) << 8 | (sync & 0x0f) << 4 | 0x0404);
    return f;
}
static void si_send(nh_part *p, si_chip *c) {
    lora_frame *f = &c->sent;
    *f = si_as(c);
    f->begins = nh_now(p);
    f->dbm = si_dbm(c);
    if (c->reg[SI_MODEM_2] & 8)
        nh_fault(p, "TxContinuousMode: the model sends one frame");
    if (c->reg[SI_PA_CONFIG] >> 7 != SI_PA_HP) {
        nh_fault(p, "sends out of %s, and the antenna is at the other amplifier", SI_PA_HP ? "RFO" : "PA_BOOST");
        /* What gets over inside of the chip. Estimate. */
        f->dbm -= 40;
    }
    /* Table 33: the lower amplifier ends at +15 dBm whatever the formula says. */
    if (!SI_PA_HP)
        f->dbm = fmin(f->dbm, 15);
    if (si_sending(c) > si_limit(c))
        nh_fault(p, "%.0f dBm take %.0f mA, and RegOcp allows %.0f mA: nobody knows what comes out", si_dbm(c),
                 si_sending(c) * 1e3, si_limit(c) * 1e3);
    for (int i = 0; i < f->size; i++)
        f->data[i] = c->buffer[(c->reg[SI_TX_BASE] + i) & 0xff];
    c->on_air = true;
    c->ends = lora_ends(f);
    nh_radio(p, f, sizeof *f);
}

/* Table 10, bands 2 and 3, with 62.5, 125, 250 and 500 kHz from SF6 on; narrower ones have as much less as
 * their noise. */
static double si_least(const si_chip *c) {
    static const uint8_t LEAST[4][7] = {{123, 128, 131, 134, 135, 137, 140},
                                        {121, 125, 128, 131, 134, 136, 137},
                                        {118, 122, 125, 128, 131, 133, 134},
                                        {112, 118, 121, 124, 127, 129, 130}};
    int bw = si_width(c), sf = si_row(c);
    return bw < 6 ? -LEAST[0][sf] + 10 * nh_log10(si_bandwidth(c) / 62.5e3) : -LEAST[bw - 6][sf];
}
static bool si_would_hear(const si_chip *c) {
    return c->busy == NH_NEVER && !si_missing(c);
}
static void si_listen(nh_part *p, si_chip *c) {
    if (!si_listens(c) || c->since == NH_NEVER || c->follows >= 0 || !si_would_hear(c))
        return;
    lora_frame as = si_as(c);
    int i = lora_find(&c->ear, &as, nh_now(p), c->since, si_least(c));
    if (i < 0)
        return;
    const lora_frame *f = &c->ear.in[i];
    /* Page 40: a preamble that is longer than it expects is dropped. */
    if (f->preamble > as.preamble)
        return;
    nh_time locked = (f->begins > c->since ? f->begins : c->since) + (nh_time)LORA_LOCK * lora_symbol(f);
    if (locked >= c->window)
        return;
    c->window = NH_NEVER;
    c->follows = (int8_t)i;
    c->header = f->begins + lora_to_header(f);
    c->ends = lora_ends(f);
}
/* It goes on, or gives up if it was to hear one frame only. */
static void si_lose(nh_part *p, si_chip *c) {
    if (c->mode == SI_RX_ONCE) {
        si_raise(c, SI_RX_TIMEOUT);
        si_enter(p, c, SI_STANDBY);
        return;
    }
    si_forget(c);
    c->since = nh_now(p);
}
static void si_header(nh_part *p, si_chip *c) {
    const lora_frame *f = &c->ear.in[c->follows];
    bool implicit = c->reg[SI_MODEM_1] & 1;
    c->header = NH_NEVER;
    if (!implicit && (!f->has_header || c->ear.spoiled[c->follows] || f->size > c->reg[SI_MOST])) {
        si_lose(p, c);
        return;
    }
    if (!implicit) {
        c->reg[SI_HOP_CHANNEL] = (uint8_t)((c->reg[SI_HOP_CHANNEL] & 0xbf) | (f->has_crc ? 0x40 : 0));
        if (!++c->reg[SI_HEADERS + 1])
            c->reg[SI_HEADERS]++;
    }
    /* Page 42: without a header it comes all the same. */
    si_raise(c, SI_VALID_HEADER);
}
static uint8_t si_byte(double v) {
    return (uint8_t)lround(fmin(fmax(v, 0), 255));
}
/* Section 5.5.5, the low port. Note 3: with a signal above the noise the register rises by 15 for 16 dB. */
static void si_loudness(si_chip *c, const lora_frame *f) {
    double dbm = lora_rssi(f, LORA_BESIDE), snr = dbm - lora_noise(f->bandwidth);
    /* What it reports ends somewhere above 10 dB. Estimate. */
    c->reg[SI_SNR] = (uint8_t)(int8_t)lround(4 * fmin(fmax(snr, -30), 12));
    c->reg[SI_PACKET_RSSI] = si_byte(snr < 0 ? dbm + 164 - snr : (dbm + 164) * 15 / 16);
    double off = si_hertz(c) - f->hertz;
    int32_t fei = (int32_t)lround(off * 32e6 / 16777216 / (f->bandwidth / 500e3));
    c->reg[SI_FEI] = (uint8_t)(fei >> 16 & 15);
    c->reg[SI_FEI + 1] = (uint8_t)(fei >> 8);
    c->reg[SI_FEI + 2] = (uint8_t)fei;
}
static void si_received(nh_part *p, si_chip *c) {
    lora_frame as = si_as(c);
    const lora_frame *f = &c->ear.in[c->follows];
    bool spoiled = c->ear.spoiled[c->follows];
    if (!as.has_header && (f->has_header || f->size != as.size || f->cr != as.cr || f->has_crc != as.has_crc))
        spoiled = true;
    if (f->slow != as.slow)
        spoiled = true;
    int size = as.has_header ? f->size : as.size;
    c->reg[SI_RX_CURRENT] = c->rx_next;
    for (int i = 0; i < size; i++) {
        uint8_t byte = i < f->size ? f->data[i] : 0;
        /* Which bits of a damaged frame are wrong nobody can say; that some are is enough. */
        c->buffer[(c->rx_next + i) & 0xff] = spoiled ? (uint8_t)(byte ^ (0x5a + 29 * i)) : byte;
    }
    c->rx_next = c->reg[SI_RX_BYTE_AT] = (uint8_t)(c->rx_next + size);
    c->reg[SI_RX_BYTES] = (uint8_t)size;
    si_loudness(c, f);
    bool bad = spoiled && (as.has_header ? f->has_crc : as.has_crc);
    if (!bad && !++c->reg[SI_PACKETS + 1])
        c->reg[SI_PACKETS]++;
    si_raise(c, (uint8_t)(SI_RX_DONE | (bad ? SI_CRC_ERROR : 0)));
    if (c->mode == SI_RX_ONCE) {
        si_enter(p, c, SI_STANDBY);
        return;
    }
    si_forget(c);
    c->since = nh_now(p);
}

/* ------------------------------------------------------------------ registers */

static uint8_t si_loudest(nh_part *p, const si_chip *c) {
    if (!si_listens(c) || !si_would_hear(c))
        return 0;
    double most = lora_noise(si_bandwidth(c));
    for (int i = 0; i < LORA_AT_ONCE; i++)
        if (c->ear.there[i] && lora_ends(&c->ear.in[i]) > nh_now(p) &&
            fabs(c->ear.in[i].hertz - si_hertz(c)) < c->ear.in[i].bandwidth)
            most = fmax(most, lora_rssi(&c->ear.in[i], LORA_BESIDE));
    return si_byte(most + 164);
}
static bool si_foreign(const si_chip *c, int at) {
    return (!c->lora || c->shared) && at >= 0x0d && at < 0x40;
}
static uint8_t si_read(nh_part *p, const si_chip *c, int at) {
    if (si_foreign(c, at))
        return 0;
    if (at == SI_FIFO)
        return c->lora && c->mode != SI_SLEEP ? c->buffer[c->reg[SI_FIFO_AT]] : 0;
    if (at == SI_RSSI)
        return si_loudest(p, c);
    /* Bits 0 and 1: it has a preamble and is in lock; 2: a frame comes; 3: its header was right. */
    if (at == SI_MODEM_STAT) {
        bool follows = c->follows >= 0 && si_listens(c);
        bool locked = follows && nh_now(p) >= c->ear.in[c->follows].begins + LORA_LOCK * si_symbol(c);
        return (uint8_t)((follows ? c->ear.in[c->follows].cr << 5 : 0) | (follows ? 0 : 0x10) | (locked ? 7 : 0) |
                         (locked && c->header == NH_NEVER ? 8 : 0));
    }
    return c->reg[at];
}
/* What may change in sleep, standby and while a synthesizer settles only: pages 38, 40 and 109. */
static bool si_static(int at) {
    return (at >= SI_FRF && at < SI_FRF + 3) || at == SI_TX_BASE || at == SI_RX_BASE ||
           (at >= SI_MODEM_1 && at <= SI_HOPS) || at == SI_MODEM_3 || at == SI_OPTIMIZE || at == SI_INVERT ||
           at == SI_THRESHOLD || at == SI_SYNC;
}
static void si_write(nh_part *p, si_chip *c, int at, uint8_t v) {
    bool works = c->mode == SI_TX || c->mode >= SI_RX;
    if (si_foreign(c, at)) {
        nh_fault(p, "register 0x%02x is written on the FSK page, which the model does not know", (unsigned)at);
        return;
    }
    if (works && si_static(at))
        nh_fault(p, "register 0x%02x is written while it sends or listens; that belongs into standby", (unsigned)at);
    switch (at) {
    case SI_FIFO:
        if (!c->lora || c->mode == SI_SLEEP || works) {
            nh_fault(p, "the FIFO is filled in standby of LoRa mode only");
            if (c->mode == SI_SLEEP || !c->lora)
                return;
        }
        c->buffer[c->reg[SI_FIFO_AT]] = v;
        return;
    case SI_OP_MODE:
        if (c->mode == SI_SLEEP)
            c->lora = v >> 7;
        else if (c->lora != v >> 7)
            nh_fault(p, "LongRangeMode changes in sleep only; the chip ignores it");
        c->shared = v >> 6 & 1;
        c->reg[SI_OP_MODE] = (uint8_t)((v & 0x4f) | (c->lora ? 0x80 : 0));
        /* The same mode again starts nothing, except where it ends by itself. */
        if ((v & 7) != c->mode)
            si_enter(p, c, v & 7);
        return;
    case SI_IRQ:
        c->reg[SI_IRQ] &= (uint8_t)~v;
        return;
    case SI_MOST:
    case SI_FIFO_AT:
    case SI_IRQ_MASK:
        break;
    default:
        /* What only the chip writes. */
        if ((at >= SI_RX_CURRENT && at <= SI_HOP_CHANNEL) || at == SI_RX_BYTE_AT || (at >= SI_FEI && at < SI_FEI + 5) ||
            at == 0x42)
            return;
    }
    c->reg[at] = v;
}

static uint32_t spi_word(nh_part *p, void *state, uint32_t in, int bits) {
    si_chip *c = state;
    if (!bits) {
        c->got = 0;
        c->deaf = c->ready != NH_NEVER;
        return 0;
    }
    if (c->deaf) {
        /* That NSS alone is low as the power comes harms nobody. */
        if (!c->got)
            nh_fault(p, "it is spoken to before it is there: 10 ms after its supply, 5 ms after a reset");
        c->got = 1;
        return 0;
    }
    if (!c->got) {
        c->got = 1;
        c->address = (uint8_t)in;
        return si_read(p, c, c->address & 0x7f);
    }
    int at = c->address & 0x7f;
    if (c->address & 0x80)
        si_write(p, c, at, (uint8_t)in);
    if (at == SI_FIFO)
        c->reg[SI_FIFO_AT] += c->lora && !c->shared;
    else
        c->address = (uint8_t)((c->address & 0x80) | ((at + 1) & 0x7f));
    si_tell(p, c);
    return si_read(p, c, c->address & 0x7f);
}
static void spi_over(nh_part *p, void *state, bool whole) {
    si_chip *c = state;
    if (!whole && !c->deaf)
        nh_fault(p, "NSS rises within a byte");
}

/* ------------------------------------------------------------------ time */

static void si_settled(nh_part *p, si_chip *c) {
    nh_time now = nh_now(p);
    c->busy = NH_NEVER;
    /* Somebody may have changed something since. */
    if (c->mode == SI_TX && si_missing(c)) {
        si_enter(p, c, SI_TX);
    } else if (c->mode == SI_TX) {
        si_send(p, c);
    } else if (si_listens(c)) {
        c->since = now;
        int symbols = (c->reg[SI_MODEM_2] & 3) << 8 | c->reg[SI_SYMBOLS];
        if (c->mode == SI_RX_ONCE)
            c->window = now + (nh_time)symbols * si_symbol(c);
        si_listen(p, c);
    } else if (c->mode == SI_CAD) {
        c->since = now;
        c->ends = now + si_symbol(c) + (nh_time)(32e12 / si_bandwidth(c));
    }
}
/* Figure 12, for SF6 to SF12, in hundredths of a symbol. */
static void si_detect(nh_part *p, si_chip *c) {
    static const uint8_t WHOLE[7] = {225, 192, 179, 175, 177, 181, 186};
    nh_time now = nh_now(p);
    if (!c->processing) {
        lora_frame as = si_as(c);
        c->heard = false;
        for (int i = 0; i < LORA_AT_ONCE; i++) {
            const lora_frame *f = &c->ear.in[i];
            c->heard |= c->ear.there[i] && f->sf == as.sf && f->bandwidth == as.bandwidth &&
                        f->inverted == as.inverted && fabs(f->hertz - as.hertz) <= 0.25 * f->bandwidth &&
                        lora_rssi(f, LORA_BESIDE) >= si_least(c) && f->begins <= c->since &&
                        f->begins + f->preamble * lora_symbol(f) >= now;
        }
        c->processing = true;
        c->ends = c->since + (nh_time)(WHOLE[si_row(c)] / 100.0 * (double)si_symbol(c));
        return;
    }
    si_raise(c, (uint8_t)(SI_CAD_DONE | (c->heard ? SI_CAD_DETECTED : 0)));
    si_enter(p, c, SI_STANDBY);
}
static void si_wake(nh_part *p, void *state) {
    si_chip *c = state;
    nh_time now = nh_now(p);
    if (c->ready <= now)
        c->ready = NH_NEVER;
    if (c->busy <= now)
        si_settled(p, c);
    if (c->header <= now)
        si_header(p, c);
    if (c->ends <= now) {
        c->ends = NH_NEVER;
        if (c->mode == SI_TX) {
            c->on_air = false;
            si_raise(c, SI_TX_DONE);
            si_enter(p, c, SI_STANDBY);
        } else if (c->mode == SI_CAD) {
            si_detect(p, c);
        } else if (c->follows >= 0) {
            si_received(p, c);
        }
    }
    if (c->window <= now) {
        si_raise(c, SI_RX_TIMEOUT);
        si_enter(p, c, SI_STANDBY);
    }
    si_tell(p, c);
}

/* ------------------------------------------------------------------ callbacks */

static void si_power(nh_part *p, void *state, bool on) {
    si_chip *c = state;
    if (!on)
        return;
    c->low = NH_NEVER;
    c->mode = SI_STANDBY;
    nh_pull(p, SI_NRESET, NH_HIGH);
    si_reset(p, c, 10e-3);
    si_tell(p, c);
}
static void si_edge(nh_part *p, void *state, int pin, bool high) {
    si_chip *c = state;
    if (pin == SI_NRESET) {
        if (!high) {
            c->low = nh_now(p);
        } else if (c->low != NH_NEVER) {
            nh_time low = nh_now(p) - c->low;
            c->low = NH_NEVER;
            if (low >= 100 * NH_US)
                si_reset(p, c, 5e-3);
            else
                nh_note(p, "NRESET was low for %.0f us; it needs 100 us", (double)low / (double)NH_US);
        }
        si_tell(p, c);
        return;
    }
    if (c->low == NH_NEVER)
        spi_edge(p, state, &c->wire, pin, high);
}
static uint32_t si_spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    si_chip *c = state;
    return c->low == NH_NEVER ? spi_asked(p, state, &c->wire, port, in, bits) : 0xff;
}
static void si_radio(nh_part *p, void *state, const uint8_t *bytes, size_t length) {
    si_chip *c = state;
    if (lora_comes(&c->ear, nh_now(p), bytes, length) < 0)
        return;
    si_listen(p, c);
    si_tell(p, c);
}

#define SX1278_MODEL(symbol)                                                                                           \
    const nh_model symbol = {                                                                                          \
        .name = #symbol,                                                                                               \
        .state_size = sizeof(si_chip),                                                                                 \
        .power = si_power,                                                                                             \
        .wake = si_wake,                                                                                               \
        .edge = si_edge,                                                                                               \
        .spi = si_spi,                                                                                                 \
        .radio = si_radio,                                                                                             \
    }

#endif
