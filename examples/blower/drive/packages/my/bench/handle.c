/* handle.c - the other end of the thin wires: `v rpm` every 50 ms, 8N1 at 115200, and a console for what comes back.
 * `send handle "v 12000\n"` types a line of one's own; whoever does that sets `talks` to 0 first. */
#include "nh_model.h"

#include <stdio.h>
#include <string.h>

#define EVERY (50 * NH_MS)
#define BIT_PS 8680556u

enum { ROOM = 4096 };

typedef struct handle_state {
    uint16_t first, waiting;
    bool sending;
    char queue[ROOM];
} handle_state;

static void next(nh_part *p, handle_state *h) {
    h->sending = h->waiting > 0;
    if (!h->sending)
        return;
    nh_msg m = {.bit_ps = BIT_PS, .bits = 8, .length = 1, .data = {(uint8_t)h->queue[h->first]}};
    nh_send(p, PORT_UART, &m);
}

static void put(nh_part *p, handle_state *h, char c) {
    if (h->waiting == ROOM) {
        nh_fault(p, "more than %d bytes wait to be sent", ROOM);
        return;
    }
    h->queue[(h->first + h->waiting++) % ROOM] = c;
    if (!h->sending)
        next(p, h);
}

static void wake(nh_part *p, void *state) {
    if (nh_stimulus(p, STIM_TALKS) >= 0.5) {
        char line[24];
        snprintf(line, sizeof line, "v %.0f\n", nh_stimulus(p, STIM_RPM));
        for (const char *c = line; *c; c++)
            put(p, state, *c);
    }
    nh_wake_at(p, nh_now(p) + EVERY);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_msg as = {.bit_ps = BIT_PS, .bits = 8, .length = 1};
    nh_listen(p, PORT_UART, &as);
    nh_drive(p, PIN_TX, NH_HIGH);
    /* The drive wakes up when the handle switches its supply on, and that is at the start of every scenario. */
    nh_wake_at(p, nh_now(p) + 20 * NH_MS);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)port, (void)m, (void)good;
    handle_state *h = state;
    h->first = (uint16_t)((h->first + 1) % ROOM);
    h->waiting--;
    next(p, h);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    (void)state, (void)port;
    if (m->flags & NH_BAD)
        nh_note(p, "a damaged character");
    else
        nh_console(p, m->data[0]);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_RESTS)
        nh_drive(p, PIN_TX, value >= 0.5 ? NH_HIGH : NH_LOW);
}

static void console(nh_part *p, void *state, uint8_t byte) {
    put(p, state, (char)byte);
}

const nh_model handle = {.name = "handle",
                         .state_size = sizeof(handle_state),
                         .power = power,
                         .wake = wake,
                         .sent = sent,
                         .heard = heard,
                         .stimulus = stimulus,
                         .console = console};
