/* Starts a chip over SPI as its datasheet says and prints, for ever, accelerations in mg and
 * rates in tenths of a degree a second. */
#include "nh_model.h"
#include <stdio.h>
#include <stdlib.h>

typedef struct transfer {
    uint16_t n;        /* how many bytes */
    uint8_t out[2];    /* the first two */
    uint32_t pause_us; /* after it */
    char name;         /* what is told is printed behind this letter, if there is one */
    uint8_t at;        /* where it begins */
    int32_t full; /* what a word of 32768 stands for, 5003: 65.5 to the degree; 0: a byte is told; below 0: the low byte
                     first */
} transfer;

/* The master of the chip switches the magnetometer on and fetches 9 bytes from ST1 on for each sample. */
static const transfer STORY[] = {
    {2, {0x03, 0x10}, 10},                 /* SPI alone */
    {2, {0x80, 0}, 10, 'I', 1},            /* identity */
    {2, {0x06, 0x01}, 100},                /* awake */
    {2, {0x7f, 0x20}, 10},                 /* bank 2 */
    {2, {0x00, 10}, 10},                   /* 102.3 Hz */
    {2, {0x01, 0x1b}, 10},                 /* 500 degrees/s, 51 Hz */
    {2, {0x14, 0x19}, 10},                 /* 2 g, 50 Hz */
    {2, {0x7f, 0x30}, 10},                 /* bank 3 */
    {2, {0x01, 0x07}, 10},                 /* 345.6 kHz */
    {2, {0x13, 0x0c}, 10},                 /* slave 4: the magnetometer, */
    {2, {0x14, 0x31}, 10},                 /* its CNTL2 */
    {2, {0x16, 0x08}, 10},                 /* 100 Hz */
    {2, {0x15, 0x80}, 10},                 /* once */
    {2, {0x03, 0x8c}, 10},                 /* slave 0: read it */
    {2, {0x04, 0x10}, 10},                 /* from ST1 on */
    {2, {0x05, 0x89}, 10},                 /* 9 bytes */
    {2, {0x7f, 0x00}, 10},                 /* bank 0 */
    {2, {0x11, 0x01}, 10},                 /* a pulse for each sample */
    {2, {0x03, 0x30}, 80000},              /* the master runs */
    {2, {0x97, 0}, 10, 'M', 1},            /* 40: slave 4 has been served, nobody was missing */
    {7, {0xad, 0}, 10, 'a', 1, 2000},      /* for ever from here */
    {7, {0xb3, 0}, 10, 'g', 1, 5003},      /* */
    {8, {0xbc, 0}, 10000, 'f', 1, -49152}, /* and the field in tenths of a microtesla */
};

typedef struct reader {
    uint8_t step, got[8];
    bool ended;
    int half, sent;
} reader;

static void tell(nh_part *p, const reader *r, const transfer *t) {
    char text[60];
    int n = snprintf(text, sizeof text, "%c", t->name);
    if (!t->name)
        return;
    if (!t->full)
        n += snprintf(text + n, sizeof text - (size_t)n, "%02x", r->got[t->at]);
    for (int i = 0; t->full && i < 3; i++) {
        const uint8_t *two = r->got + t->at + 2 * i;
        int word = (int16_t)(t->full < 0 ? two[1] << 8 | two[0] : two[0] << 8 | two[1]);
        n += snprintf(text + n, sizeof text - (size_t)n, " %d",
                      (word * abs(t->full) + (word < 0 ? -16384 : 16384)) / 32768);
    }
    for (int i = 0; i < n; i++)
        nh_console(p, (uint8_t)text[i]);
    nh_console(p, ' ');
}

static void send(nh_part *p, reader *r) {
    const transfer *t = &STORY[r->step];
    uint8_t mode = nh_stimulus(p, STIM_MODE) > 0.5 ? NH_CPOL | NH_CPHA : 0;
    uint8_t byte = r->sent < 2 ? t->out[r->sent] : 0;
    nh_msg m = nh_spi_word(byte, 8, (uint32_t)(nh_stimulus(p, STIM_PERIOD) * NH_S), mode);
    nh_send(p, PORT_BUS, &m);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    reader *r = state;
    (void)port;
    int n = STORY[r->step].n;
    r->got[r->sent++ & 7] = (uint8_t)nh_value(m);
    if (r->sent < n) {
        send(p, r);
        return;
    }
    r->half = 16 * n + 1;
    nh_wake_at(p, nh_now(p) + 100 * NH_NS);
}

static void wake(nh_part *p, void *state) {
    reader *r = state;
    int last = sizeof STORY / sizeof *STORY - 1, n = STORY[r->step].n;
    const transfer *t = &STORY[r->step];
    nh_time half = (nh_time)(nh_stimulus(p, STIM_PERIOD) * NH_S / 2);
    bool mode3 = nh_stimulus(p, STIM_MODE) > 0.5;
    int bit = r->half - 1;
    if (r->ended) {
        r->ended = false;
        r->step = r->step < last ? r->step + 1 : (uint8_t)(last - 2);
        r->half = 0;
        nh_wake_at(p, nh_now(p) + 1);
        return;
    }
    if (r->half == 0) {
        nh_drive(p, PIN_CS, NH_LOW);
        nh_drive(p, PIN_MOSI, t->out[0] >> 7 ? NH_HIGH : NH_LOW);
        for (int i = 0; i < 8; i++)
            r->got[i] = 0;
    } else if (bit == 0 && nh_stimulus(p, STIM_WORDS) > 0.5) {
        r->sent = 0;
        send(p, r);
        nh_wake_at(p, NH_NEVER);
        return;
    } else if (bit < 16 * n) {
        /* Data changes as the clock falls and is taken as it rises. */
        bool rises = mode3 ? bit & 1 : !(bit & 1);
        int place = (bit + (mode3 ? 0 : 1)) / 2, byte = place / 8;
        if (rises) {
            int now = bit / 2;
            bool level = nh_level(p, PIN_MISO);
            r->got[now / 8 & 7] = (uint8_t)(r->got[now / 8 & 7] << 1 | level);
        } else if (byte < n) {
            nh_drive(p, PIN_MOSI, byte < 2 && t->out[byte] >> (7 - place % 8) & 1 ? NH_HIGH : NH_LOW);
        }
        nh_drive(p, PIN_SCK, rises ? NH_HIGH : NH_LOW);
    } else {
        nh_drive(p, PIN_CS, NH_HIGH);
        tell(p, r, t);
        r->ended = true;
        nh_wake_at(p, nh_now(p) + t->pause_us * NH_US);
        return;
    }
    r->half++;
    nh_wake_at(p, nh_now(p) + half);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_drive(p, PIN_CS, NH_HIGH);
    nh_drive(p, PIN_SCK, nh_stimulus(p, STIM_MODE) > 0.5 ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + 101 * NH_MS);
}

const nh_model reader_model = {
    .name = "reader", .state_size = sizeof(reader), .power = power, .wake = wake, .heard = heard};
