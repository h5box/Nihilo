/* A module that works: address 2, 40.0 C, state 0. Answers 5 ms after the last byte of a sound request. */
#include "node.h"

typedef struct {
    node n;
} state;

static void power(nh_part *p, void *v, bool on) {
    (void)v;
    if (on)
        node_on(p);
}

static void wake(nh_part *p, void *v) {
    state *s = v;
    const uint8_t *in = s->n.in;
    if (s->n.got < 8 || in[0] != 2 || in[1] != 3 || node_crc(in, 6) != (in[6] | in[7] << 8))
        return;
    const uint8_t answer[7] = {2, 3, 4, 400 >> 8, 400 & 0xff, 0, 0};
    for (int i = 0; i < 7; i++)
        s->n.out[i] = answer[i];
    node_talk(p, &s->n, 7);
}

static void sent(nh_part *p, void *v, int port, const nh_msg *m, bool good) {
    state *s = v;
    (void)m;
    (void)good;
    if (port == PORT_OWN)
        node_sent(p, &s->n);
}

static void heard(nh_part *p, void *v, int port, const nh_msg *m) {
    state *s = v;
    if (port != PORT_OWN || s->n.talking)
        return;
    node_heard(p, &s->n, m);
    nh_wake_at(p, nh_now(p) + 5 * NH_MS);
}

const nh_model neighbour = {
    .name = "neighbour", .state_size = sizeof(state), .power = power, .wake = wake, .heard = heard, .sent = sent};
