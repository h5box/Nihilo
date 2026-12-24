/* Starts a chip over SPI as its datasheet says and prints, for ever, accelerations in mg and
 * rates in tenths of a degree a second. */
#include "nh_model.h"
#include <stdio.h>

typedef struct transfer {
    uint16_t n;        /* how many bytes */
    uint8_t out[2];    /* the first two */
    uint32_t pause_us; /* after it */
    char name;         /* what is told is printed behind this letter, if there is one */
    uint8_t at;        /* where it begins */
    int32_t full;      /* what a word of 32768 stands for; 0: a byte is told */
} transfer;

static const transfer STORY[] = {
    {3, {0x80, 0}, 250},                /* a dummy: the rising edge at its end chooses SPI */
    {3, {0x80, 0}, 10, 'I', 2},         /* identity */
    {2, {0x7c, 0}, 500},                /* no saving of power */
    {2, {0x59, 0}, 10},                 /* here comes */
    {8193, {0x5e, 0}, 10},              /* the configuration */
    {2, {0x59, 1}, 20100},              /* that was it */
    {3, {0xa1, 0}, 10, 'S', 2},         /* 1: it has started */
    {2, {0x40, 0xa8}, 10},              /* 100 Hz */
    {2, {0x41, 0}, 10},                 /* 2 g */
    {2, {0x42, 0xa9}, 10},              /* 200 Hz */
    {2, {0x43, 2}, 10},                 /* 500 degrees/s */
    {2, {0x54, 0x0a}, 10},              /* INT2 push-pull, active high */
    {2, {0x58, 0x40}, 10},              /* tells of new data */
    {2, {0x7d, 0x0e}, 60000},           /* all on */
    {8, {0x8c, 0}, 10, 'a', 2, 2000},   /* for ever from here */
    {8, {0x92, 0}, 5000, 'g', 2, 5000}, /* until here */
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
        int word = (int16_t)(two[1] << 8 | two[0]);
        n += snprintf(text + n, sizeof text - (size_t)n, " %d", (word * t->full + (word < 0 ? -16384 : 16384)) / 32768);
    }
    for (int i = 0; i < n; i++)
        nh_console(p, (uint8_t)text[i]);
    nh_console(p, ' ');
}

static int length(nh_part *p, const reader *r) {
    int n = STORY[r->step].n;
    return n > 8 && nh_stimulus(p, STIM_SHORT) > 0.5 ? n - 1 : n;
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
    int n = length(p, r);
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
    int last = sizeof STORY / sizeof *STORY - 1, n = length(p, r);
    const transfer *t = &STORY[r->step];
    nh_time half = (nh_time)(nh_stimulus(p, STIM_PERIOD) * NH_S / 2);
    bool mode3 = nh_stimulus(p, STIM_MODE) > 0.5;
    int bit = r->half - 1;
    if (r->ended) {
        r->ended = false;
        r->step = r->step < last ? r->step + 1 : (uint8_t)(last - 1);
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
    nh_wake_at(p, nh_now(p) + 5 * NH_MS);
}

const nh_model reader_model = {
    .name = "reader", .state_size = sizeof(reader), .power = power, .wake = wake, .heard = heard};
