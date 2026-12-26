/* A frame to the board is 0x41, its length, a code, data and the sum of all but the first byte, high half added to the
 * low one. The board sends blocks of 558 bytes without end: 10 to find the beginning, 512 of two curves, and what it
 * has to answer: a code that counts, a length of two bytes, data and a sum of the same kind. */
#include "nh_model.h"

#include <stdio.h>

enum { HEAD = 522, BLOCK = 558, QUEUE = 64, EXECUTE = 2, GET = 3, SET = 4, MODE = 8, SPEED = 10 };
#define BAUD 1500000
#define PAUSE (200 * NH_US)

typedef struct {
    uint8_t block[BLOCK], queue[QUEUE], answered;
    int came, first, waiting;
    nh_time last;
    bool sending;
} desk_state;

static nh_msg character(uint8_t byte) {
    return (nh_msg){.bit_ps = 1000000000000u / BAUD, .bits = 8, .length = 1, .data = {byte}};
}

static void next(nh_part *p, desk_state *d) {
    d->sending = d->waiting > 0;
    if (!d->sending)
        return;
    nh_msg m = character(d->queue[d->first]);
    nh_send(p, PORT_UART, &m);
}

static void put(nh_part *p, desk_state *d, uint8_t byte) {
    if (d->waiting == QUEUE)
        nh_fault(p, "too much at once");
    else
        d->queue[(d->first + d->waiting++) % QUEUE] = byte;
}

static void frame(nh_part *p, desk_state *d, uint8_t code, int length, const uint8_t *data) {
    unsigned sum = (unsigned)length + 1 + code;
    put(p, d, 0x41);
    put(p, d, (uint8_t)(length + 1));
    put(p, d, code);
    for (int i = 0; i < length; i++)
        put(p, d, data[i]), sum += data[i];
    put(p, d, (uint8_t)((sum & 0xff) + (sum >> 8)));
    if (!d->sending)
        next(p, d);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    int32_t v = (int32_t)value;
    if (index == STIM_MODE)
        frame(p, state, SET, 2, (uint8_t[]){MODE, (uint8_t)v});
    if (index == STIM_SPEED)
        frame(p, state, SET, 5,
              (uint8_t[]){SPEED, (uint8_t)v, (uint8_t)(v >> 8), (uint8_t)(v >> 16), (uint8_t)(v >> 24)});
    if (index == STIM_RUN)
        frame(p, state, EXECUTE, 1, (uint8_t[]){v ? 1 : 2});
    if (index == STIM_ASK)
        frame(p, state, GET, 1, (uint8_t[]){(uint8_t)v});
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)port, (void)m, (void)good;
    desk_state *d = state;
    d->first = (d->first + 1) % QUEUE;
    d->waiting--;
    next(p, d);
}

static void answer(nh_part *p, desk_state *d) {
    const uint8_t *a = d->block + HEAD;
    int length = a[1] + (a[2] << 8);
    if (a[0] == d->answered || length > BLOCK - HEAD - 4)
        return;
    unsigned sum = 0;
    for (int i = 0; i < 3 + length; i++)
        sum += a[i];
    int32_t number = 0;
    for (int i = 0; i < length && i < 4; i++)
        number |= (int32_t)((uint32_t)a[3 + i] << (8 * i));
    if (length == 2)
        number = (int16_t)number;
    d->answered = a[0];
    /* The first blocks hold nothing. An answer that is spoilt is missed by who has asked. */
    if (a[3 + length] != (uint8_t)((sum & 0xff) + (sum >> 8)))
        return;
    char text[40];
    snprintf(text, sizeof text, "%s %d\n", (a[0] & 0xf0) == 0xf0 ? "ok" : "no", (int)number);
    for (const char *c = text; *c; c++)
        nh_console(p, (uint8_t)*c);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)port;
    desk_state *d = state;
    if (nh_now(p) - d->last > PAUSE)
        d->came = 0;
    d->last = nh_now(p);
    for (int i = 0; i < m->length; i++) {
        if (d->came < BLOCK)
            d->block[d->came] = m->data[i];
        if (++d->came == BLOCK)
            answer(p, d);
    }
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_drive(p, PIN_TX, NH_HIGH);
    nh_msg as = character(0);
    nh_listen(p, PORT_UART, &as);
}

const nh_model desk = {.name = "desk",
                       .state_size = sizeof(desk_state),
                       .power = power,
                       .stimulus = stimulus,
                       .heard = heard,
                       .sent = sent};
