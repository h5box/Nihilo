/* What a node does with bytes: sends a frame, collects what it hears. */
#ifndef NODE_H
#define NODE_H
#include "nh_model.h"

typedef struct {
    uint8_t out[16], in[64];
    int total, sent, done, got;
    bool talking;
    nh_time last;
} node;

static uint16_t node_crc(const uint8_t *bytes, int n) {
    unsigned crc = 0xffff;
    for (int i = 0; i < n; i++) {
        crc ^= bytes[i];
        for (int k = 0; k < 8; k++)
            crc = crc & 1 ? crc >> 1 ^ 0xa001 : crc >> 1;
    }
    return (uint16_t)crc;
}

static uint32_t node_bit(nh_part *p) {
    return (uint32_t)(1e12 / nh_param(p, PARAM_BAUD));
}

static void node_on(nh_part *p) {
    nh_msg as = {.bit_ps = node_bit(p), .bits = 8};
    nh_listen(p, PORT_OWN, &as);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 40 * NH_NS, true);
}

static void node_more(nh_part *p, node *n) {
    while (n->sent < n->total && nh_can_send(p, PORT_OWN)) {
        nh_msg m = nh_character(n->out[n->sent++], node_bit(p));
        nh_send(p, PORT_OWN, &m);
    }
}

/* `n` bytes in out[], the checksum is added here. */
static void node_talk(nh_part *p, node *n, int length) {
    uint16_t crc = node_crc(n->out, length);
    n->out[length] = (uint8_t)crc;
    n->out[length + 1] = (uint8_t)(crc >> 8);
    n->total = length + 2;
    n->sent = n->done = n->got = 0;
    n->talking = true;
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 40 * NH_NS, false);
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 40 * NH_NS, true);
    node_more(p, n);
}

/* True when the last byte is out and the pair is free again. */
static bool node_sent(nh_part *p, node *n) {
    if (!n->talking)
        return false;
    n->done++;
    node_more(p, n);
    if (n->done < n->total)
        return false;
    n->talking = false;
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 40 * NH_NS, false);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 40 * NH_NS, true);
    return true;
}

/* A pause of 3 ms begins a new frame. A character that is damaged counts, with a wrong value. */
static void node_heard(nh_part *p, node *n, const nh_msg *m) {
    if (n->talking)
        return;
    if (nh_now(p) - n->last > 3 * NH_MS)
        n->got = 0;
    n->last = nh_now(p);
    if (n->got < (int)sizeof n->in)
        n->in[n->got++] = m->flags & NH_BAD ? (uint8_t)(m->data[0] ^ 0xa5) : m->data[0];
}

#endif
